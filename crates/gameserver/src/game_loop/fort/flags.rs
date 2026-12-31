//! The combat flags (`CombatFlag`, `FortSiegeManager`): they lie in the
//! fortress once every barracks is taken, and a clan leader carries one to the
//! pole.

use crate::game_loop::clans;
use crate::game_loop::fort::is_under_siege;
use crate::game_loop::helpers::{
    client_for_player, object_name, send_message, send_sm_bare_to_player, send_sm_to_player,
};
use crate::game_loop::items::ground_items::{DropSource, despawn_ground_item, spawn_ground_item};
use crate::game_loop::items::{destroy_with_message, unequip_if_worn, use_equippable_item_now};
use crate::game_loop::npc::teleporter::has_combat_flag;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::world::World;
use data::model::fort::COMBAT_FLAG;
use data::model::inventory::Inventory;
use network::server_packets::{SmParam, sm_ids};

/// `CombatFlag.spawnMe` of those nobody carries and that lie nowhere.
pub(super) fn spawn(world: &mut World, fort_id: i32) {
    let count = world.forts.get(&fort_id).map_or(0, |f| f.flags.len());
    for i in 0..count {
        let Some(flag) = world.forts.get(&fort_id).map(|f| f.flags[i]) else {
            return;
        };
        if flag.ground_oid != 0 || flag.carrier != 0 {
            continue;
        }
        let oid = spawn_ground_item(
            world,
            COMBAT_FLAG,
            1,
            0,
            flag.x,
            flag.y,
            flag.z,
            0,
            // It lies until the siege is over.
            DropSource::CursedWeapon,
        );
        if let Some(fort) = world.forts.get_mut(&fort_id) {
            fort.flags[i].ground_oid = oid;
        }
    }
}

/// `unSpawnFlags`, at the end of the siege.
pub(super) fn unspawn(world: &mut World, fort_id: i32) {
    let Some(flags) = world.forts.get(&fort_id).map(|f| f.flags.clone()) else {
        return;
    };
    for flag in flags {
        if flag.carrier != 0 {
            take_away(world, flag.carrier);
        }
        if flag.ground_oid != 0
            && let Some(region) = region_cell_of(world, flag.ground_oid)
        {
            despawn_ground_item(world, flag.ground_oid, region);
        }
    }
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        for flag in &mut fort.flags {
            flag.carrier = 0;
            flag.ground_oid = 0;
        }
    }
}

/// `FortSiegeManager.checkIfCanPickup`. F260: a rider picked the flag up and
/// then could not hold it, so it sat in the bag; the rider is refused before.
pub(crate) fn can_pick_up(world: &World, player_oid: i32) -> bool {
    if has_combat_flag(world, player_oid) {
        return false;
    }
    let clan_id = clans::clan_of_or_zero(world, player_oid);
    if world.clans.get(&clan_id).map(|c| c.leader_id) != Some(player_oid) {
        if let Some(client) = client_for_player(world, player_oid) {
            send_message(
                world,
                client,
                "The flag can only be picked up by a clan leader.",
            );
        }
        return false;
    }
    let Some(fort_id) = maybe_position(world, player_oid)
        .and_then(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z))
    else {
        return false;
    };
    let Some(siege) = world
        .sieges
        .get(&fort_id)
        .filter(|s| s.is_attacker(clan_id))
    else {
        return false;
    };
    if !siege.in_progress {
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED,
            &[SmParam::ItemName(COMBAT_FLAG)],
        );
        return false;
    }
    let mounted = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(data::model::Player::is_mounted);
    if mounted {
        send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        );
        return false;
    }
    true
}

/// `activateCombatFlag`, with the flag just put in the bag: it goes into the
/// carrier's hands and everyone in the battle hears of it.
pub(crate) fn picked_up(world: &mut World, player_oid: i32, ground_oid: i32) {
    let Some((fort_id, index)) = world.forts.values().find_map(|f| {
        f.flags
            .iter()
            .position(|flag| flag.ground_oid == ground_oid)
            .map(|i| (f.id, i))
    }) else {
        return;
    };
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.flags[index].ground_oid = 0;
        fort.flags[index].carrier = player_oid;
    }
    let item = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.first_of_item(COMBAT_FLAG).map(|i| i.object_id));
    if let Some(item) = item {
        let client = client_for_player(world, player_oid).unwrap_or(0);
        use_equippable_item_now(world, client, player_oid, item);
    }
    super::announce(
        world,
        fort_id,
        sm_ids::C1_HAS_ACQUIRED_THE_FLAG,
        &[SmParam::Text(object_name(world, player_oid))],
    );
}

/// `CombatFlag.dropIt`: out of the hands and gone.
fn take_away(world: &mut World, player_oid: i32) {
    let item = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.first_of_item(COMBAT_FLAG).map(|i| i.object_id));
    let Some(item) = item else {
        return;
    };
    let client = client_for_player(world, player_oid).unwrap_or(0);
    unequip_if_worn(world, client, player_oid, item);
    destroy_with_message(world, client, player_oid, item, 1);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// `dropCombatFlag` and what Java does with a flag outside a fortress: the
/// player no longer has one, and while the siege runs it lies at its place
/// again. Nothing happens to a player without a flag.
pub(crate) fn drop_flag(world: &mut World, player_oid: i32) {
    if !has_combat_flag(world, player_oid) {
        return;
    }
    let fort = world
        .forts
        .values_mut()
        .find(|f| f.flags.iter().any(|flag| flag.carrier == player_oid));
    let mut fort_id = 0;
    if let Some(fort) = fort {
        fort_id = fort.id;
        for flag in &mut fort.flags {
            if flag.carrier == player_oid {
                flag.carrier = 0;
            }
        }
    }
    take_away(world, player_oid);
    let taken_all = world
        .forts
        .get(&fort_id)
        .is_some_and(|f| f.commanders().is_empty());
    if taken_all && is_under_siege(world, fort_id) {
        spawn(world, fort_id);
    }
}

/// `FortManager.getFort(player)`.
fn fort_around(world: &World, player_oid: i32) -> Option<i32> {
    let p = maybe_position(world, player_oid)?;
    let fort_id = world.data.zone_data.siege_fort_at(p.x, p.y, p.z)?;
    world.forts.contains_key(&fort_id).then_some(fort_id)
}

/// `TakeFort.instant`: the flag is on the pole, the fortress is the clan's.
pub(crate) fn display(world: &mut World, player_oid: i32) {
    let clan_id = clans::clan_of_or_zero(world, player_oid);
    if let Some(fort_id) = fort_around(world, player_oid)
        && clan_id != 0
    {
        super::set_owner(world, fort_id, clan_id, true);
    }
}

/// `TakeFortStart.instant`: both sides hear whose clan is at the pole.
pub(crate) fn announce_display(world: &World, player_oid: i32) {
    let clan_id = clans::clan_of_or_zero(world, player_oid);
    if let Some(fort_id) = fort_around(world, player_oid)
        && clan_id != 0
    {
        super::announce(
            world,
            fort_id,
            sm_ids::S1_CLAN_IS_TRYING_TO_DISPLAY_A_FLAG,
            &[SmParam::Text(clans::clan_name_or_empty(world, clan_id))],
        );
    }
}

/// `SiegeZone.onExit` of a flag carrier: the flag goes back, and so do the
/// siege golems.
pub(crate) fn leave_field(world: &mut World, player_oid: i32) {
    if !has_combat_flag(world, player_oid) {
        return;
    }
    drop_flag(world, player_oid);
    for servitor in crate::game_loop::servitor::servitors_of(world, player_oid) {
        let golem = crate::game_loop::npc::npc_template(world, servitor)
            .is_some_and(|t| t.race == Some(data::enums::Race::SiegeWeapon as i32));
        if golem {
            crate::game_loop::servitor::unsummon(world, servitor);
        }
    }
}
