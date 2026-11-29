//! Time-limited items: Java `Item._time`, `scheduleLifeTimeTask`,
//! `endOfLife` and `ItemLifeTimeTaskManager`.
//!
//! - A new instance whose template declares a `time` (minutes) expires that
//!   long after its creation ([`ItemInstance::time`], epoch millis, `-1`
//!   when permanent). The whole item keeps its expiry through a trade, a
//!   private store, a warehouse and a mail; a split stack is a new item with
//!   a new expiry, as Java's `createItem`.
//! - The item packets write the remaining seconds, else -9999.
//! - Every second the in-game players' inventory and warehouse items past
//!   their time end their life; so do the already expired ones at enter world
//!   (`EnterWorld`'s `scheduleLifeTimeTask` sweep).
//! - `endOfLife`: a worn item comes off, the item is destroyed, and the owner
//!   gets "$s1 has expired." (6153).
//!
//! Java quirks kept:
//! - the sweep ends an item when `now > time`, the enter world check when
//!   `time - now <= 0`;
//! - a time-limited item never scatters on death, never crystallizes and is
//!   never augmented (those checks read [`ItemInstance::is_time_limited`]).
//!
//! Differences:
//! - Java registers each item in a map and checks the map every second; the
//!   port scans the in-game players' items instead. An offline player's
//!   item waits for the next enter world either way.
//! - Pet inventory and clan warehouse items have no player owner in Java's
//!   `asPlayer`, so they never end; the port does not visit them either.
//!
//! [`ItemInstance::time`]: crate::model::inventory::ItemInstance::time
//! [`ItemInstance::is_time_limited`]: crate::model::inventory::ItemInstance::is_time_limited

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::inventory::{Inventory, Warehouse};
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `ItemLifeTimeTaskManager`'s fixed rate.
const SWEEP_MS: u64 = 1000;

/// Arms the sweep at boot (`ItemLifeTimeTaskManager.getInstance()`).
pub(crate) fn start(world: &mut World) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SWEEP_MS),
        ScheduledTask::ItemLifeTimeSweep,
    );
}

/// The fixed-rate task.
pub(crate) fn handle_sweep(world: &mut World) {
    sweep(world, world.now_millis());
    start(world);
}

/// `ItemLifeTimeTaskManager.run`: every item whose time is past ends.
pub(crate) fn sweep(world: &mut World, now: i64) {
    let players: Vec<(u32, i32)> = world.in_game_clients().collect();
    for (client_id, player) in players {
        for (item_oid, in_warehouse) in timed_items(world, player, |time| now > time) {
            end_of_life(world, client_id, player, item_oid, in_warehouse);
        }
    }
}

/// `EnterWorld`'s `scheduleLifeTimeTask` over the inventory, then the
/// warehouse: an item already out of time ends now.
pub(crate) fn on_enter_world(world: &mut World, client_id: u32, player: i32) {
    let now = world.now_millis();
    for (item_oid, in_warehouse) in timed_items(world, player, |time| time - now <= 0) {
        end_of_life(world, client_id, player, item_oid, in_warehouse);
    }
}

/// The player's time-limited items `ended` picks, inventory first, each with
/// whether it sits in the warehouse.
fn timed_items(world: &World, player: i32, ended: impl Fn(i64) -> bool) -> Vec<(i32, bool)> {
    let pick = |inv: &Inventory, in_warehouse: bool| {
        inv.items()
            .iter()
            .filter(|it| it.is_time_limited() && ended(it.time))
            .map(|it| (it.object_id, in_warehouse))
            .collect::<Vec<_>>()
    };
    let mut out = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| pick(inv, false))
        .unwrap_or_default();
    if let Some(wh) = world.objects.get_component::<Warehouse>(&player) {
        out.extend(pick(&wh.0, true));
    }
    out
}

/// `Item.endOfLife`.
fn end_of_life(world: &mut World, client_id: u32, player: i32, item_oid: i32, in_warehouse: bool) {
    let item_id;
    if in_warehouse {
        let Some(wh) = world.objects.get_component_mut::<Warehouse>(&player) else {
            return;
        };
        let Some(it) = wh.0.by_object_id(item_oid).copied() else {
            return;
        };
        item_id = it.item_id;
        wh.0.remove_by_object_id(item_oid, it.count);
    } else {
        let Some(it) = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(item_oid).copied())
        else {
            return;
        };
        item_id = it.item_id;
        crate::game_loop::items::unequip_if_worn(world, client_id, player, item_oid);
        if let Some(change) =
            inventory::remove_inventory_item_change(world, player, item_oid, it.count)
        {
            inventory::send_inventory_update(world, player, vec![change]);
        }
    }
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_HAS_EXPIRED,
        &[SmParam::ItemName(item_id)],
    );
}
