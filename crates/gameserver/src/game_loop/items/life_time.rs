//! Time-limited items expire worn or not, also in the private warehouse and pet
//! bag; clan warehouse and mail items never expire.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::items;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::inventory::{Inventory, ItemInstance, PetInventory, Warehouse};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{SmParam, sm_ids};

/// An item that arrives later with little time left is still noticed within
/// this.
const IDLE_CHECK_MS: i64 = 1_000;

pub(crate) fn on_enter_world(world: &mut World, player_oid: i32) {
    check(world, player_oid);
}

pub(crate) fn on_player_leave_world(world: &mut World, player_oid: i32) {
    world.item_life_checks.remove(&player_oid);
}

pub(crate) fn on_check(world: &mut World, player_oid: i32) {
    if world.item_life_checks.get(&player_oid) != Some(&world.tick) {
        return;
    }
    check(world, player_oid);
}

/// `(object id, item id, count)`.
fn run_out(items: &[ItemInstance], now: i64) -> Vec<(i32, i32, i64)> {
    items
        .iter()
        .filter(|it| it.is_time_limited() && it.time <= now)
        .map(|it| (it.object_id, it.item_id, it.count))
        .collect()
}

fn check(world: &mut World, player_oid: i32) {
    let now = world.now_millis();
    let Some(inv) = world.objects.get_component::<Inventory>(&player_oid) else {
        world.item_life_checks.remove(&player_oid);
        return;
    };
    let expired = run_out(inv.items(), now);
    let stored = world
        .objects
        .get_component::<Warehouse>(&player_oid)
        .map_or(&[][..], |wh| wh.0.items());
    let expired_in_warehouse = run_out(stored, now);
    let in_pet_bag = world
        .objects
        .get_component::<PetInventory>(&player_oid)
        .map_or(&[][..], |pi| pi.0.items());
    let expired_in_pet_bag = run_out(in_pet_bag, now);
    let nearest = inv
        .items()
        .iter()
        .chain(stored)
        .chain(in_pet_bag)
        .filter(|it| it.time > now)
        .map(|it| it.time - now)
        .min();
    for (item_oid, item_id, _) in expired {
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
    if !expired_in_pet_bag.is_empty() {
        for &(item_oid, item_id, count) in &expired_in_pet_bag {
            if let Some(pi) = world.objects.get_component_mut::<PetInventory>(&player_oid) {
                pi.0.remove_by_object_id(item_oid, count);
            }
            helpers::send_sm_to_player(
                world,
                player_oid,
                sm_ids::S1_HAS_EXPIRED,
                &[SmParam::ItemName(item_id)],
            );
        }
        if crate::game_loop::servitor::pet_of(world, player_oid).is_some() {
            crate::game_loop::servitor::send_pet_item_list(world, player_oid);
        }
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
        inventory::send_inventory_update(world, player_oid, &[change]);
    }
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::S1_HAS_EXPIRED,
        &[SmParam::ItemName(item_id)],
    );
}
