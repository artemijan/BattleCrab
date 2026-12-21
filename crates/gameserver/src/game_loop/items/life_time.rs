//! Time-limited items — `Item.scheduleLifeTimeTask` / `Item.endOfLife` /
//! `taskmanager.ItemLifeTimeTaskManager`.
//!
//! An item whose template declares `<set name="time">` (minutes) is born with
//! an expiry stamp ([`ItemInstance::time`], epoch milliseconds) and is
//! destroyed when it passes, worn or not, with `$s1 has expired.`
//!
//! Java keeps one manager entry per `Item` and looks at them every second.
//! Here each online player has one [`ScheduledTask::ItemLifeTimeCheck`]: it
//! expires what is due and re-arms for the nearest stamp left in the bag, or
//! for [`IDLE_CHECK_MS`] when the bag holds none, which is how an item that
//! arrives later is noticed. A stamp is at least a minute away when an item is
//! created, so only an item *moved* in with under a minute left can outlive its
//! stamp, and by less than that minute.
//!
//! The owner's private warehouse is looked at with the bag, as Java's manager
//! holds every restored `Item` wherever it lies: what runs out there is
//! destroyed there (`player.getWarehouse().destroyItem`), with the same
//! message.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::items;
use crate::model::inventory::{Inventory, Warehouse};
use crate::network::server_packets::{SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// How long until the next look when nothing in the bag is timed.
const IDLE_CHECK_MS: i64 = 60_000;

/// `EnterWorld`'s `item.scheduleLifeTimeTask()` sweep: what ran out while the
/// player was away goes now, and the check is armed.
pub(crate) fn on_enter_world(world: &mut World, player_oid: i32) {
    check(world, player_oid);
}

/// The armed check dies with the session; a firing still in flight no longer
/// matches and is dropped.
pub(crate) fn on_player_leave_world(world: &mut World, player_oid: i32) {
    world.item_life_checks.remove(&player_oid);
}

/// A [`ScheduledTask::ItemLifeTimeCheck`] firing.
pub(crate) fn on_check(world: &mut World, player_oid: i32) {
    if world.item_life_checks.get(&player_oid) != Some(&world.tick) {
        return;
    }
    check(world, player_oid);
}

fn check(world: &mut World, player_oid: i32) {
    let now = world.now_millis();
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        world.item_life_checks.remove(&player_oid);
        return;
    };
    let expired: Vec<(i32, i32)> = inv
        .items()
        .iter()
        .filter(|it| it.is_time_limited() && it.time <= now)
        .map(|it| (it.object_id, it.item_id))
        .collect();
    let stored = world
        .objects
        .get_component::<Warehouse>(&player_oid)
        .map_or(&[][..], |wh| wh.0.items());
    let expired_in_warehouse: Vec<(i32, i32, i64)> = stored
        .iter()
        .filter(|it| it.is_time_limited() && it.time <= now)
        .map(|it| (it.object_id, it.item_id, it.count))
        .collect();
    let nearest = inv
        .items()
        .iter()
        .chain(stored)
        .filter(|it| it.time > now)
        .map(|it| it.time - now)
        .min();
    for (item_oid, item_id) in expired {
        end_of_life(world, player_oid, item_oid, item_id);
    }
    for (item_oid, item_id, count) in expired_in_warehouse {
        if let Some(wh) = world.objects.get_component_mut::<Warehouse>(&player_oid) {
            wh.0.remove_by_object_id(item_oid, count);
        }
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::S1_HAS_EXPIRED,
            &[SmParam::ItemName(item_id)],
        );
    }
    let due =
        world.tick + ms_to_ticks(nearest.map_or(IDLE_CHECK_MS, |ms| ms.min(IDLE_CHECK_MS))).max(1);
    world.item_life_checks.insert(player_oid, due);
    world.scheduler.schedule(
        due,
        ScheduledTask::ItemLifeTimeCheck {
            player_object_id: player_oid,
        },
    );
}

/// `Item.endOfLife`: take it off, destroy it, tell the owner.
fn end_of_life(world: &mut World, player_oid: i32, item_oid: i32, item_id: i32) {
    let client_id = helpers::client_for_player(world, player_oid).unwrap_or(0);
    items::unequip_if_worn(world, client_id, player_oid, item_oid);
    let count = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map_or(1, |it| it.count);
    if let Some(change) =
        inventory::remove_inventory_item_change(world, player_oid, item_oid, count)
    {
        inventory::send_inventory_update(world, player_oid, vec![change]);
    }
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::S1_HAS_EXPIRED,
        &[SmParam::ItemName(item_id)],
    );
}
