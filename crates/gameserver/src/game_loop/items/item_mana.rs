//! A template `duration` makes a shadow item: it loses 1 mana a minute while
//! worn and is destroyed at 0. Spend mana only from the beat, the clicked
//! item's equip and enter-world, never from `finish_equip_change`.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_to_client, send_to_client};
use crate::game_loop::items::item_is_equipped;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, items};
use data::model::inventory::Inventory;
use network::server_packets::{self as sp, SmParam, sm_ids};
use tracing::warn;

pub const MANA_CONSUMPTION_TICKS: u64 = 600;

pub fn is_shadow_item(mana_left: i32) -> bool {
    mana_left >= 0
}

pub(crate) fn schedule_consume_mana_task(world: &mut World, player_oid: i32, item_oid: i32) {
    if world.item_mana_consuming.contains_key(&item_oid) {
        return;
    }
    let due = world.tick + MANA_CONSUMPTION_TICKS;
    world.item_mana_consuming.insert(item_oid, due);
    world.scheduler.schedule(
        due,
        ScheduledTask::ItemManaTick {
            player_object_id: player_oid,
            item_object_id: item_oid,
        },
    );
}

/// The flags are keyed by object ids that survive into the next session, so
/// they must be dropped here; a beat still in flight then no longer matches and
/// is discarded.
pub(crate) fn on_player_leave_world(world: &mut World, player_oid: i32) {
    let owned: Vec<i32> = inventory::get_inventory_items_oids(world, player_oid);
    for oid in owned {
        world.item_mana_consuming.remove(&oid);
    }
}

pub(crate) fn on_mana_tick(world: &mut World, player_oid: i32, item_oid: i32) {
    // A beat from an earlier session must be ignored, or two beats would drain
    // the item twice as fast.
    if world.item_mana_consuming.get(&item_oid) != Some(&world.tick) {
        return;
    }
    let offline = world.offline_traders.contains_key(&player_oid);
    if offline || helpers::client_for_player(world, player_oid).is_none() {
        return;
    }
    decrease_mana(world, player_oid, item_oid, true, 1);
}

pub(crate) fn decrease_mana(
    world: &mut World,
    player_oid: i32,
    item_oid: i32,
    reset_consuming_mana: bool,
    count: i32,
) {
    let Some((item_id, mana)) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.by_object_id(item_oid)
                .map(|it| (it.item_id, it.mana_left))
        })
    else {
        return;
    };
    if !is_shadow_item(mana) {
        return;
    }
    let left = (mana - count).max(0);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player_oid) {
        inv.set_mana_left(item_oid, left);
    }
    if reset_consuming_mana {
        world.item_mana_consuming.remove(&item_oid);
    }
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    let warning = match left {
        10 => Some(sm_ids::S1_S_REMAINING_MANA_IS_NOW_10),
        5 => Some(sm_ids::S1_S_REMAINING_MANA_IS_NOW_5),
        1 => Some(sm_ids::S1_S_REMAINING_MANA_IS_NOW_1_IT_WILL_DISAPPEAR_SOON),
        _ => None,
    };
    if let Some(sm) = warning {
        send_sm_to_client(world, client_id, sm, &[SmParam::ItemName(item_id)]);
    }

    if left > 0 {
        if !world.item_mana_consuming.contains_key(&item_oid)
            && item_is_equipped(world, player_oid, item_oid)
        {
            schedule_consume_mana_task(world, player_oid, item_oid);
        }
        let changes = inventory::modified_changes(world, player_oid, &[item_oid]);
        inventory::send_inventory_update(world, player_oid, &changes);
        return;
    }

    send_to_client(
        world,
        client_id,
        sp::system_message_with(
            sm_ids::S1_S_REMAINING_MANA_IS_NOW_0_AND_THE_ITEM_HAS_DISAPPEARED,
            &[SmParam::ItemName(item_id)],
        ),
    );
    world.item_mana_consuming.remove(&item_oid);
    items::unequip_if_worn(world, client_id, player_oid, item_oid);
    let Some(change) = inventory::remove_inventory_item_change(world, player_oid, item_oid, 1)
    else {
        warn!("item_mana: {item_oid} vanished before its mana-0 destroy.");
        return;
    };
    inventory::send_inventory_update(world, player_oid, &[change]);
}

pub(crate) fn on_item_equipped(world: &mut World, player_oid: i32, item_oid: i32) {
    decrease_mana(world, player_oid, item_oid, false, 1);
}

pub(crate) fn on_enter_world(world: &mut World, player_oid: i32) {
    let worn: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    is_shadow_item(it.mana_left) && inv.paperdoll_slot_of(it.object_id).is_some()
                })
                .map(|it| it.object_id)
                .collect()
        });
    for item_oid in worn {
        decrease_mana(world, player_oid, item_oid, false, 1);
    }
}
