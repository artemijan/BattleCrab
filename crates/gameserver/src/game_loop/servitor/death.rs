use super::PetInfoKind;
use super::notify_owner;
use super::npc_template_id;
use super::send_pet_info;
use super::send_pet_item_list;
use super::set_pet_link;
use super::sync_pet_row;
use crate::game_loop::character::inventory;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model;
use data::model::components::summons::PetOf;
use data::model::inventory::Inventory;
pub(crate) fn pet_do_die(world: &mut World, pet_oid: i32) -> Option<i32> {
    use network::server_packets::sm_ids;
    let owner = super::owner_of(world, pet_oid)?;
    world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&pet_oid)?;

    (world.script_hooks.on_pet_death)(world, pet_oid);

    let in_arena =
        crate::game_loop::space::zones::in_zone(world, pet_oid, data::zone_data::ZoneKind::Pvp);
    let in_siege = crate::game_loop::combat::pvp::active_siege_residence(world, pet_oid).is_some();
    if !crate::game_loop::combat::duel::is_in_duel(world, owner) && (!in_arena || in_siege) {
        pet_death_penalty(world, owner, pet_oid);
    }

    notify_owner(world, owner, sm_ids::THE_PET_HAS_BEEN_KILLED_IF_YOU_DON_T_RESURRECT_IT_WITHIN_24_HR_THE_PET_S_BODY_WILL_DISAPPEAR_ALONG_WITH_ALL_THE_PET_S_ITEMS, &[]);
    sync_pet_row(world, owner);
    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);
    Some(owner)
}

fn pet_death_penalty(world: &mut World, owner: i32, pet_oid: i32) {
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };
    let Some(npc_id) = npc_template_id(world, pet_oid) else {
        return;
    };
    let (this_level, next_level) = {
        let Some(t) = world.data.pet_data.get(npc_id) else {
            return;
        };
        (t.exp_for_level(pet.level), t.exp_for_level(pet.level + 1))
    };
    let band = (next_level - this_level).max(0).to_f64();
    let percent_lost = (-0.07 * f64::from(pet.level)) + 6.5;
    let lost = ((band * percent_lost) / 100.0).round().to_i64();

    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::summons::PetOf>(&pet_oid)
    {
        p.exp_before_death = p.exp;
    }
    super::exp::add_exp(world, owner, pet_oid, -lost);
}

pub(crate) fn pet_restore_exp(world: &mut World, pet_oid: i32, restore_percent: f64) {
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };
    if pet.exp_before_death <= 0 {
        return;
    }
    let regained = (((pet.exp_before_death - pet.exp).to_f64() * restore_percent) / 100.0)
        .round()
        .to_i64();
    if let Some(owner) = super::owner_of(world, pet_oid) {
        super::exp::add_exp(world, owner, pet_oid, regained);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::summons::PetOf>(&pet_oid)
    {
        p.exp_before_death = 0;
    }
}

/// Destroys the pet for good: the collar and its saved row go, so the pet's bag
/// is handed back first.
pub(crate) fn pet_decay(world: &mut World, pet_oid: i32) {
    let Some(owner) = super::owner_of(world, pet_oid) else {
        return;
    };
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };

    let carried: Vec<model::inventory::ItemInstance> = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&owner)
        .map_or_default(|pi| pi.0.items().to_vec());
    if let Some(pi) = world
        .objects
        .get_component_mut::<data::model::inventory::PetInventory>(&owner)
    {
        pi.0 = Inventory::default();
    }
    let mut changes = Vec::new();
    for item in carried {
        let Some(oid) = world.alloc_object_id() else {
            break;
        };
        let World { data, objects, .. } = world;
        if let Some(inv) = objects.get_component_mut::<model::inventory::Inventory>(&owner) {
            changes.extend(inv.receive_moved(&data.item_data, oid, &item, item.count));
        }
        crate::game_loop::character::inventory::record_item_change(
            world,
            owner,
            item.item_id,
            item.count,
            "pet_death",
        );
    }
    if !changes.is_empty() {
        inventory::send_inventory_update(world, owner, &changes);
    }

    let collar = pet.collar_object_id;
    let collar_item_id = inventory::item_id_of(world, owner, collar);
    let removed = inventory::remove_inventory_item_change(world, owner, collar, 1);
    if let Some(change) = removed {
        if let Some(item_id) = collar_item_id {
            notify_owner(
                world,
                owner,
                network::server_packets::sm_ids::S1_DISAPPEARED,
                &[network::server_packets::SmParam::ItemName(item_id)],
            );
        }
        inventory::send_inventory_update(world, owner, &[change]);
        crate::game_loop::space::visibility::refresh_char_info(world, owner);
    }
    world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&owner)
        .map(|p| p.0.remove(&collar));
    let _ = world.db.send(db::DbCommand::DeletePetRow {
        collar_object_id: collar,
    });

    set_pet_link(world, owner, None);
    send_pet_item_list(world, owner);
}

/// Under Noblesse Blessing only that buff is lost and the rest are remembered;
/// any other death remembers nothing.
pub(crate) fn store_effects_on_death(world: &mut World, summon_oid: i32) {
    use data::model::skill::effect_flag;
    if !world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&summon_oid)
        || world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&summon_oid)
            .is_none_or(|v| v.dead)
    {
        return;
    }
    let blessed = crate::game_loop::skills::abnormal::flags_of(world, summon_oid)
        & effect_flag::NOBLESS_BLESSING
        != 0;
    if blessed {
        crate::game_loop::skills::effects::expire_buffs_where(world, summon_oid, |_, buff| {
            !buff.passive && buff.effect_flags & effect_flag::NOBLESS_BLESSING != 0
        });
    }
    super::restore::store_effects(world, summon_oid, blessed);
    crate::game_loop::skills::effects::stop_effects_on_death(
        world,
        summon_oid,
        effect_flag::RESURRECTION_SPECIAL,
    );
}

pub(crate) fn hand_hate_to_owner(world: &mut World, summon_oid: i32) {
    use data::model::npc::AggroList;
    let Some(owner) = super::owner_of(world, summon_oid) else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, summon_oid) else {
        return;
    };
    let instance = crate::game_loop::helpers::instance_of(world, summon_oid);
    for npc in world.npcs_visible_from(region) {
        if npc == summon_oid || crate::game_loop::helpers::instance_of(world, npc) != instance {
            continue;
        }
        if world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&npc)
            .is_none_or(|v| v.dead)
        {
            continue;
        }
        let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc) else {
            continue;
        };
        let Some(info) = aggro.0.get(&summon_oid).copied() else {
            continue;
        };
        let entry = aggro.0.entry(owner).or_default();
        entry.damage += info.damage;
        entry.hate += info.hate;
    }
}
