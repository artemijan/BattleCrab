use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components;
use data::model::components::social::PartyRef;
use data::model::equip_conditions::weapon_mask_of_id;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::skill;

pub(super) fn is_player(world: &World, object_id: i32) -> bool {
    object_id != 0 && world.objects.has_component::<Player>(&object_id)
}

pub(super) fn charges(world: &World, object_id: i32) -> i32 {
    helpers::player(world, object_id).map_or(0, |p| p.charges)
}

pub(super) fn weapon_mask(world: &World, object_id: i32) -> Option<(u32, bool)> {
    weapon_mask_of_id(
        crate::game_loop::combat::attack::active_weapon_id(world, object_id),
        &world.data.item_data,
    )
}

pub(super) fn has_shield(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::LHand))
        .filter(|&id| id != 0)
        .is_some_and(|id| {
            world.data.item_data.armor_type(id) == data::item_data::kinds::ArmorType::Shield
        })
}

/// Slots use the non-quest inventory size.
pub(super) fn free_percent(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let inv = world.objects.get_component::<Inventory>(&object_id)?;
    let slot_limit = crate::game_loop::stats::weight::inventory_limit(world, object_id).max(1);
    let load_limit = crate::game_loop::stats::weight::max_load(world, object_id).max(1);
    let used_slots = inv.non_quest_size(&world.data.item_data);
    let load = data::model::inventory::total_load(inv, &world.data);
    Some((
        100 - (used_slots.to_i32() * 100 / slot_limit),
        100 - (load * 100 / i64::from(load_limit)).to_i32(),
    ))
}

pub(super) fn vital_percent(world: &World, object_id: i32, vital: skill::Vital) -> Option<i32> {
    let v = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)?;
    let (cur, max) = match vital {
        skill::Vital::Hp => (v.cur_hp, f64::from(v.max_hp)),
        skill::Vital::Mp => (v.cur_mp, f64::from(v.max_mp)),
        skill::Vital::Cp => {
            let cp = world
                .objects
                .get_component::<components::stats::PlayerVitals>(&object_id)?;
            (cp.cur_cp, f64::from(cp.max_cp))
        }
    };
    if max <= 0.0 {
        return None;
    }
    Some((cur * 100.0 / max).to_i32())
}

pub(crate) fn race_of(world: &World, object_id: i32) -> Option<data::enums::Race> {
    if object_id == 0 {
        return None;
    }
    if let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)
    {
        return world
            .data
            .npc_data
            .get(npc.npc_id)
            .and_then(|t| t.race)
            .and_then(data::enums::Race::from_ordinal);
    }
    helpers::player_race(world, object_id)
}

pub(super) fn target_in_my_party(
    world: &World,
    caster: i32,
    target: i32,
    include_me: bool,
) -> bool {
    let target = if is_player(world, target) {
        target
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
        owner
    } else {
        return false;
    };
    let party_of = |oid: i32| world.comp_opt::<PartyRef>(oid).map(|p| p.0);
    match party_of(caster) {
        None => include_me && caster == target,
        Some(mine) => {
            let same = party_of(target) == Some(mine);
            if include_me {
                same
            } else {
                same && caster != target
            }
        }
    }
}

/// A corpse that has already decayed out of the world does not count.
pub(super) fn is_consumable_corpse(world: &World, target: i32) -> bool {
    if target == 0 {
        return false;
    }
    let monster = world
        .objects
        .get_component::<data::model::npc::Npc>(&target)
        .and_then(|npc| world.data.npc_data.get(npc.npc_id))
        .is_some_and(data::npc_data::NpcTemplate::is_monster);
    let summon = crate::game_loop::servitor::owner_of(world, target).is_some();
    (monster || summon) && helpers::is_dead(world, target)
}

pub(super) fn is_door(world: &World, target: i32) -> bool {
    target != 0
        && world
            .objects
            .has_component::<data::model::door::Door>(&target)
}

pub(super) fn is_chest(world: &World, target: i32) -> bool {
    world
        .objects
        .get_component::<data::model::npc::Npc>(&target)
        .is_some_and(|npc| {
            world
                .data
                .npc_data
                .get(npc.npc_id)
                .is_some_and(|t| t.type_name == "Chest")
        })
}

pub(super) fn knows_skill(world: &World, target: i32, skill_id: i32) -> bool {
    if let Some(t) = crate::game_loop::npc::npc_template(world, target) {
        // A pet's skill counts at the pet's level, `level > 70 ? 7 + (level -
        // 70) / 5 : level / 10`, so 0 below level 10.
        if let Some(pet) = world
            .objects
            .get_component::<components::summons::PetOf>(&target)
            && pet.level < 10
        {
            return false;
        }
        return t.skill_list.iter().any(|&(id, _)| id == skill_id);
    }
    // The grants kept apart from the book (option, soul crystal and clan
    // skills) count too.
    world
        .objects
        .get_component::<components::skills::SkillBook>(&target)
        .is_some_and(|b| b.0.contains_key(&skill_id))
        || world
            .objects
            .get_component::<components::skills::OptionSkills>(&target)
            .is_some_and(|o| o.0.contains_key(&skill_id))
        || world
            .objects
            .get_component::<components::skills::ClanSkills>(&target)
            .is_some_and(|c| c.0.contains_key(&skill_id))
}

pub(super) fn is_clan_leader(world: &World, p: &Player) -> bool {
    p.clan_id != 0
        && world
            .clans
            .get(&p.clan_id)
            .is_some_and(|c| c.leader_id == p.object_id)
}
