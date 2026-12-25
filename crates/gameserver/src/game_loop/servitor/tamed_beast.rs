//! The Beast Farm tamed beast (Java `model/actor/instance/TamedBeast`) in the
//! only form Salvation creates: the "Freya beast" `BeastFarm` hands a player
//! when one of its alpine animals finishes growing.
//!
//! It takes its owner's name as its title, follows the owner, and every minute
//! eats one of the spice it was raised on (golden or crystal) from the owner's
//! bag, leaving when there is none. The template-skill buffing, the heals on
//! an attacked owner and the 20-minute clock belong to Java's other
//! (non-Freya) form, which nothing on Salvation spawns. `castBeastSkills` is
//! never called, so the skills `BeastFarm` gives the beast are not kept.
//!
//! F22: Java keeps a beast following an owner who logged out (and its food
//! check keeps eating from the offline owner's bag); here the beast leaves
//! with its owner.

use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::death::despawn_npc_by_oid;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components::space::{Position, RegionCell};
use data::model::components::stats::Vitals;
use data::model::components::summons::TamedBeastOf;
use data::model::inventory::Inventory;
use network::server_packets::{self, SmParam, sm_ids};

/// `DURATION_CHECK_INTERVAL` (60 s).
const DURATION_CHECK_TICKS: u64 = 600;
/// The follow beat and its trigger distance (Java `startFollow(owner, 100)`).
const FOLLOW_TICKS: u64 = 10;
const FOLLOW_DISTANCE: f64 = 100.0;

/// `new TamedBeast(npcId, owner, food, x, y, z, true)`: restore, spawn, take
/// the owner's name as title with the summon animation, follow the owner, and
/// start the food check (Java's `setFoodType` skips it for food 0, which
/// `BeastFarm` never hands a tamed beast).
pub(crate) fn spawn_tamed_beast(
    world: &mut World,
    npc_id: i32,
    owner: i32,
    food_item: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Option<i32> {
    let oid = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, 0)?;
    let owner_name = world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map(|p| p.name.clone());
    if let Some(npc) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&oid)
    {
        npc.title_override = owner_name;
        npc.show_summon_animation = true;
    }
    world
        .objects
        .add_components(&oid, TamedBeastOf { owner, food_item });
    crate::game_loop::npc::introduce_npc(world, oid);
    if food_item > 0 {
        world.scheduler.schedule(
            world.tick + DURATION_CHECK_TICKS,
            ScheduledTask::TamedBeastDuration { beast_oid: oid },
        );
    }
    world.scheduler.schedule(
        world.tick + FOLLOW_TICKS,
        ScheduledTask::TamedBeastFollow { beast_oid: oid },
    );
    Some(oid)
}

/// `Player.onTeleported`: "for (TamedBeast tamedBeast : _tamedBeast)
/// tamedBeast.deleteMe()" — a teleport sends the owner's beasts away rather
/// than leaving them to trot across the map.
pub(crate) fn despawn_owned_beasts(world: &mut World, owner: i32) {
    let mut beasts = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::npc::Npc, &TamedBeastOf)>(|(n, t)| {
            if t.owner == owner {
                beasts.push(n.object_id);
            }
        });
    for beast in beasts {
        despawn_npc_by_oid(world, beast);
    }
}

/// The 60 s `CheckDuration` beat of a Freya beast: one food item from the
/// owner's bag (with the "disappeared" message) and the beast's eating
/// animation, or the beast leaves.
pub(crate) fn handle_duration(world: &mut World, beast_oid: i32) {
    let Some(t) = world
        .objects
        .get_component::<TamedBeastOf>(&beast_oid)
        .copied()
    else {
        return;
    };
    let has_food = world
        .objects
        .get_component::<Inventory>(&t.owner)
        .is_some_and(|inv| inv.count_of(t.food_item) >= 1);
    if !has_food {
        despawn_npc_by_oid(world, beast_oid);
        return;
    }
    let changes = crate::game_loop::items::destroy_item_by_id(world, t.owner, t.food_item, 1);
    crate::game_loop::character::inventory::send_inventory_update(world, t.owner, changes);
    send_sm_to_player(
        world,
        t.owner,
        sm_ids::S1_DISAPPEARED,
        &[SmParam::ItemName(t.food_item)],
    );
    if let Some(region) = world
        .objects
        .get_component::<RegionCell>(&beast_oid)
        .map(|r| r.0)
    {
        broadcast::broadcast_near_region(
            world,
            region,
            &server_packets::social_action(beast_oid, 3),
        );
    }
    world.scheduler.schedule(
        world.tick + DURATION_CHECK_TICKS,
        ScheduledTask::TamedBeastDuration { beast_oid },
    );
}

/// The 1 s follow beat: trot after the tamer; if they are gone (logged out
/// or dead-and-gone), the beast leaves.
pub(crate) fn handle_follow(world: &mut World, beast_oid: i32) {
    let Some(owner) = world
        .objects
        .get_component::<TamedBeastOf>(&beast_oid)
        .map(|t| t.owner)
    else {
        return;
    };
    let owner_pos = world
        .objects
        .get_component::<data::model::Player>(&owner)
        .and_then(|_| maybe_position(world, owner));
    let Some(owner_pos) = owner_pos else {
        // Owner no longer in the world.
        despawn_npc_by_oid(world, beast_oid);
        return;
    };
    let near = world
        .objects
        .get_component::<Position>(&beast_oid)
        .is_some_and(|p| p.distance_2d(&owner_pos) <= FOLLOW_DISTANCE);
    let alive = world
        .objects
        .get_component::<Vitals>(&beast_oid)
        .is_some_and(|v| !v.dead);
    if alive && !near {
        crate::game_loop::ai::move_npc_to(world, beast_oid, owner_pos.x, owner_pos.y, owner_pos.z);
    }
    world.scheduler.schedule(
        world.tick + FOLLOW_TICKS,
        ScheduledTask::TamedBeastFollow { beast_oid },
    );
}
