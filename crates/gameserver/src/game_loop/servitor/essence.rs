//! The Essence pet window (`clientpackets/pet`): the pet's skill list,
//! learning a skill (`RequestExAcquirePetSkill`), evolving (`ExEvolvePet`)
//! and extracting (`ExTryPetExtractSystem`). Equipment is in
//! [`super::pet_equip`].
//!
//! An Essence pet's skills are all learned: the pet NPC templates declare
//! none, and `PetSkillUse` still casts only `PetData`'s level-gated skills.
//! What a learned skill does here is show in the list and, when passive,
//! pump the pet's stats.

use super::feeding::{is_hungry, npc_template_id};
use super::{pet_of, sync_collar_enchant, sync_pet_row, unsummon_servitor};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_to_player};
use crate::model::components::summons::{PetOf, PetSkills, PlayerPets};
use crate::model::skill::active_buff::ActiveBuff;
use crate::network::server_packets;
use crate::world::World;
use commons::network::PacketReader;

/// `ExEvolvePet`'s two stages: the evolve level to reach, the pet level it
/// needs, and the two items either of which pays for it.
const EVOLVE_STAGES: [(i32, i32, [i32; 2]); 2] =
    [(1, 40, [94096, 103391]), (2, 76, [94117, 103392])];

/// `pet.getAllSkills()`: the template's skills with the learned ones laid
/// over them, `(id, level)`.
pub(crate) fn pet_skills(world: &World, pet_oid: i32) -> Vec<(i32, i32)> {
    let mut all = PetSkills(
        npc_template_id(world, pet_oid)
            .and_then(|id| world.data.npc_data.get(id))
            .map(|t| t.skill_list.clone())
            .unwrap_or_default(),
    );
    if let Some(learned) = world.objects.get_component::<PetSkills>(&pet_oid) {
        for &(id, level) in &learned.0 {
            all.add(id, level);
        }
    }
    all.0
}

/// The stat pumps of the passives the pet learned past its template, one per
/// skill. The template's own passives are already the NPC stat base.
pub(crate) fn learned_passive_pumps(world: &World, pet_oid: i32) -> Vec<ActiveBuff> {
    let Some(learned) = world.objects.get_component::<PetSkills>(&pet_oid) else {
        return Vec::new();
    };
    let template = npc_template_id(world, pet_oid).and_then(|id| world.data.npc_data.get(id));
    learned
        .0
        .iter()
        .filter(|(id, _)| template.is_none_or(|t| t.skill_list.iter().all(|(i, _)| i != id)))
        .filter_map(|&(id, level)| {
            let skill = world.data.skill_data.get(id, level)?;
            (skill.operate_type == crate::model::skill::target::OperateType::Passive)
                .then(|| ActiveBuff::passive_pump(id, level, skill.stat_modifier_effects()))
        })
        .collect()
}

/// `ExPetSkillList` for the owner.
pub(crate) fn send_pet_skill_list(world: &World, owner_oid: i32, pet_oid: i32, on_enter: bool) {
    let entries: Vec<(i32, i32, i32)> = pet_skills(world, pet_oid)
        .into_iter()
        .map(|(id, level)| {
            (
                crate::game_loop::skills::replace::replacement_skill(world, pet_oid, id),
                level,
                world
                    .data
                    .skill_data
                    .get(id, level)
                    .map_or(-1, |s| s.reuse_delay_group),
            )
        })
        .collect();
    send_to_player(
        world,
        owner_oid,
        server_packets::ex_pet_skill_list(on_enter, &entries),
    );
}

/// `RequestExAcquirePetSkill` (0xD0:0x1C9): `skillId`, `skillLevel`.
///
/// Java checks neither the pet's level nor its evolve level against the row,
/// and with several items it takes the **first one it can destroy** and
/// stops: one of the listed items pays for the skill.
pub(crate) fn handle_acquire_pet_skill(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(skill_id), Some(skill_level)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = pet_of(world, player) else {
        return;
    };
    if world.data.skill_data.get(skill_id, skill_level).is_none() {
        return;
    }
    let Some(pet_type) = npc_template_id(world, pet)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.pet_type)
    else {
        return;
    };
    // `getSkills(type).stream()`: a type with no list is Java's NPE.
    let Some(items) = world
        .data
        .pet_acquire_list
        .skills(pet_type)
        .and_then(|list| {
            list.iter()
                .find(|s| s.skill_id == skill_id && s.skill_level == skill_level)
        })
        .map(|s| s.items.clone())
    else {
        return;
    };
    let paid = items.is_empty()
        || items.iter().any(|&(item_id, count)| {
            inventory::destroy_item_by_item_id(world, client_id, player, item_id, count, true)
        });
    if !paid {
        return;
    }
    add_pet_skill(world, pet, skill_id, skill_level);
    send_pet_skill_list(world, player, pet, false);
    send_to_player(
        world,
        player,
        server_packets::ex_acquire_pet_skill_result(skill_id, skill_level, true),
    );
}

/// `pet.addSkill(skill)`: into the map, then the stats a passive moves.
fn add_pet_skill(world: &mut World, pet_oid: i32, skill_id: i32, skill_level: i32) {
    if !world.objects.has_component::<PetSkills>(&pet_oid) {
        world.objects.add_components(&pet_oid, PetSkills::default());
    }
    if let Some(skills) = world.objects.get_component_mut::<PetSkills>(&pet_oid) {
        skills.add(skill_id, skill_level);
    }
    super::recalculate_pet_stats(world, pet_oid);
    crate::game_loop::skills::effects::refresh_summon_info(world, pet_oid);
}

/// `ExEvolvePet` (0xD0:0x1B2), empty: the evolve button.
pub(crate) fn handle_evolve_pet(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = pet_of(world, player) else {
        return;
    };
    let mounted = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(crate::model::Player::is_mounted);
    let fishing = world
        .objects
        .get_component::<crate::model::components::player::FishingSession>(&player)
        .is_some_and(|f| f.is_fishing);
    let in_combat = crate::game_loop::client::user_commands::in_combat;
    if mounted
        || helpers::is_dead(world, pet)
        || helpers::is_dead(world, player)
        || is_hungry(world, pet)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, player)
        || crate::game_loop::combat::duel::is_in_duel(world, player)
        || crate::game_loop::character::sit_stand::is_sitting(world, player)
        || fishing
        || in_combat(world, player)
        || in_combat(world, pet)
    {
        // "TODO: Proper system messages."
        helpers::send_message(world, client_id, "You can't evolve in this time.");
        return;
    }
    let level = world
        .objects
        .get_component::<PetOf>(&pet)
        .map_or(0, |p| p.level);
    let evolve_level = npc_template_id(world, pet)
        .and_then(|id| world.data.pet_data.get(id))
        .map_or(0, |t| t.evolve_level);
    // `else if`: the first stage's items are tried before the second's
    // stage is even looked at.
    for (target, min_level, fee) in EVOLVE_STAGES {
        if level >= min_level
            && evolve_level == target - 1
            && fee.iter().any(|&item_id| {
                inventory::destroy_item_by_item_id(world, client_id, player, item_id, 1, true)
            })
        {
            do_evolve(world, player, pet, target);
            return;
        }
    }
}

/// `ExEvolvePet.doEvolve`: unsummon, pick the new species, summon it where
/// the old one stood.
///
/// The first stage draws a species from the collar's `First` line; the second
/// takes the old npc id + 2, its `Second` counterpart. The evolve row
/// (`storeEvolvedPets`) is written before the summon, which then picks the
/// species by it as every later summon will. The first stage also grants a
/// random `PetTypes` stat skill and names the pet `"<type prefix> <random
/// name>"` (`PetDataTable.setPetName` too, the ranking's cache; the port's
/// ranking reads `pets.name` itself). The name goes on the row before the
/// summon, whose restore then flags the collar as `setName` would.
fn do_evolve(world: &mut World, player: i32, pet: i32, target: i32) {
    let Some(collar) = world
        .objects
        .get_component::<PetOf>(&pet)
        .map(|p| p.collar_object_id)
    else {
        return;
    };
    let Some(collar_item_id) = inventory::item_id_of(world, player, collar) else {
        return;
    };
    let Some(old_npc) = npc_template_id(world, pet) else {
        return;
    };
    let at = crate::game_loop::space::position::maybe_position(world, pet);
    sync_pet_row(world, player);
    unsummon_servitor(world, player);

    let candidates = world.data.pet_data.all_by_evolve(collar_item_id, target);
    if candidates.is_empty() {
        return;
    }
    let picked = candidates[commons::util::rnd::get(candidates.len() as i32) as usize].npc_id;
    if picked == -1 {
        return;
    }
    let npc_id = if target == 2 { old_npc + 2 } else { picked };
    let Some(index) = world.data.pet_data.get(npc_id).map(|t| t.index) else {
        return;
    };
    // `getNamePrefix(key) + " " + getRandomName()`.
    let pet_types = &world.data.pet_types;
    let type_skill = if target == 1 {
        pet_types.random_skill().map(|t| {
            let name = format!(
                "{} {}",
                pet_types.name_prefix(t.id).unwrap_or_default(),
                pet_types.random_name().unwrap_or_default()
            );
            (t.skill, name)
        })
    } else {
        None
    };
    if let Some(pets) = world.objects.get_component_mut::<PlayerPets>(&player)
        && let Some(row) = pets.0.get_mut(&collar)
    {
        row.evolve = Some((index, target));
        if let Some(((id, level), name)) = type_skill {
            let mut skills = PetSkills(std::mem::take(&mut row.skills));
            skills.add(id, level);
            row.skills = skills.0;
            row.name = name;
        }
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&player)
    {
        p.pending_pet_collar = Some(collar);
    }
    let Some(evolved) = super::summon_pet(world, player) else {
        return;
    };
    if let Some(pos) = at {
        super::pet::place_pet(world, evolved, pos);
    }
    sync_collar_enchant(world, player, evolved);
}

/// `Pet.setName(name)`'s collar half: a collar whose `customType2` is
/// `name == null ? 1 : 0` is set to `name != null ? 1 : 0` and its
/// `InventoryUpdate` sent.
pub(super) fn flag_collar_name(world: &mut World, player: i32, collar: i32, named: bool) {
    let (from, to) = if named { (0, 1) } else { (1, 0) };
    let changed = world
        .objects
        .get_component_mut::<crate::model::inventory::Inventory>(&player)
        .filter(|inv| {
            inv.by_object_id(collar)
                .is_some_and(|i| i.custom_type2 == from)
        })
        .and_then(|inv| inv.set_custom_type2(collar, to));
    if let Some(item) = changed {
        inventory::send_inventory_update(
            world,
            player,
            vec![crate::model::inventory::ItemChange::Modified(item)],
        );
    }
}

/// `ExTryPetExtractSystem` (0xD0:0x1CE): `itemObjId`, a collar in the bag
/// that is not the one out.
///
/// As Java writes it: the pet bag moves to the owner before the extraction
/// row is even looked up, so a refused extraction still empties it. The
/// count is `exp / extractExp`; `extractCost` is paid per extract item and
/// `defaultCost` once, then the collar is destroyed (its `pets` row stays).
pub(crate) fn handle_try_pet_extract(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::stats::weight;
    use crate::model::inventory::PetInventory;
    use crate::network::server_packets::sm_ids;
    let Some(object_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let result = |world: &World, success: bool| {
        send_to_player(
            world,
            player,
            server_packets::result_pet_extract_system(success),
        );
    };
    let Some(item_id) = inventory::item_id_of(world, player, object_id) else {
        result(world, false);
        return;
    };
    if super::active_pet_collar(world, player) == Some(object_id) {
        result(world, false);
        return;
    }
    // `getPetDataByItemId(…).getNpcId()`: not a collar is Java's NPE.
    let Some(template) = world.data.pet_data.by_item_id(item_id).cloned() else {
        return;
    };
    let (bag_weight, bag_size) =
        world
            .objects
            .get_component::<PetInventory>(&player)
            .map_or((0, 0), |pi| {
                (
                    weight::total_load(&pi.0, &world.data),
                    pi.0.items().len() as i64,
                )
            });
    if !weight::validate_weight(world, player, bag_weight)
        || !weight::validate_capacity(world, player, bag_size)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::CANNOT_BE_SENT_VIA_MAIL_SOLD_AT_A_SHOP_OR_VIA_THE_AUCTION_THE_GUARDIAN_S_INVENTORY_IS_NOT_EMPTY_PLEASE_TAKE_EVERYTHING_FROM_THERE_FIRST,
        );
        result(world, false);
        return;
    }
    let bag: Vec<i32> = world
        .objects
        .get_component::<PetInventory>(&player)
        .map(|pi| pi.0.items().iter().map(|i| i.object_id).collect())
        .unwrap_or_default();
    for item in bag {
        super::pet_equip::move_to_owner(world, player, item);
    }
    // `Pet.restore`: a saved row keeps its raw level and has its exp raised
    // to the level's floor; with none, `new Pet` starts at level 1 (the Sin
    // Eater at its owner's) lifted to the species minimum, with no exp.
    let row = world
        .objects
        .get_component::<PlayerPets>(&player)
        .and_then(|p| p.0.get(&object_id))
        .map(|r| (r.level, r.exp));
    let (level, exp) = match row {
        Some((level, exp)) => (
            level,
            exp.max(template.exp_for_level(level.max(template.min_level()))),
        ),
        None => {
            let sin_eater = world
                .data
                .npc_data
                .get(template.npc_id)
                .is_some_and(|t| t.display_id == super::SIN_EATER_DISPLAY_ID);
            let base = if sin_eater {
                world
                    .objects
                    .get_component::<crate::model::Player>(&player)
                    .map_or(1, |p| p.level)
            } else {
                1
            };
            (base.max(template.min_level()), 0)
        }
    };
    let Some(row) = world
        .data
        .pet_extract
        .get(template.pet_type, level)
        .copied()
    else {
        result(world, false);
        return;
    };
    let count = i64::from((exp / row.extract_exp.max(1)) as i32);
    let (extract_cost_id, extract_cost) = (row.extract_cost.0, row.extract_cost.1 * count);
    let (default_cost_id, default_cost) = row.default_cost;
    if inventory::count_of(world, player, extract_cost_id) >= extract_cost
        && inventory::count_of(world, player, default_cost_id) >= default_cost
    {
        if inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            extract_cost_id,
            extract_cost,
            true,
        ) && inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            default_cost_id,
            default_cost,
            true,
        ) && inventory::destroy_item_with_message(world, client_id, player, object_id, 1)
            .is_some()
        {
            // `Player.addItem` adds nothing for a count of 0.
            if count > 0 {
                inventory::give_reward(world, client_id, player, row.extract_item, count);
            }
            result(world, true);
        }
    } else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT);
        result(world, false);
    }
}
