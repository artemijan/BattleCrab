//! Fences: Java `FenceData` and the `Fence` world object.
//!
//! A fence is a world object with a box (the geo fence grid, which LOS and
//! movement test) and a client drawing (`ExColosseumFenceInfo`). A height of
//! 2 or 3 stacks one or two more drawings, each under its own object id.
//!
//! Java's quirks, kept as written:
//!
//! - **Walking out of range deletes only the base drawing**: forgetting the
//!   fence sends `DeleteObject` for its own id, and the height copies stay
//!   on the client until the fence is taken out of the world
//!   (`Fence.decayMe` deletes them).
//! - **`FenceData` and the world are separate**: a reload of the data clears
//!   the fence list (`world.fences`) without taking the fences out, so they
//!   stay drawn and blocking but `//listfence` no longer has them.
//! - `//listfence` reads Java's `ConcurrentHashMap` in its hash order; the
//!   port lists by object id.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::geo::fences::FenceShape;
use crate::model::components::space::{InstanceId, Position, RegionCell};
use crate::model::fence::{Fence, FenceState};
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::world::{World, region_of};

/// `FenceData.parseDocument`: spawn every row of `data/FenceData.xml`.
pub(crate) fn spawn_at_boot(world: &mut World) {
    for f in crate::data::fence_data::load_from(&world.data.root) {
        spawn_fence(
            world,
            (f.x, f.y, f.z),
            Some(f.name),
            (f.width, f.length, f.height),
            0,
            f.state,
        );
    }
    tracing::info!("FenceData: Loaded {} fences.", world.fences.len());
}

/// `FenceData.spawnFence`: a new fence at `(x, y, z)`, shown to the players
/// around it and added to the fence list. Returns its object id.
pub(crate) fn spawn_fence(
    world: &mut World,
    (x, y, z): (i32, i32, i32),
    name: Option<String>,
    (width, length, height): (i32, i32, i32),
    instance_id: i32,
    state: FenceState,
) -> i32 {
    let object_id = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    let mut height_ids = Vec::new();
    for _ in 1..height {
        height_ids.push(world.next_npc_object_id);
        world.next_npc_object_id += 1;
    }
    let region = region_of(x, y, z);
    world.objects.spawn(
        object_id,
        (
            Fence {
                name,
                width,
                length,
                state,
                height_ids,
            },
            Position {
                x,
                y,
                z,
                heading: 0,
            },
            RegionCell(region),
        ),
    );
    if instance_id > 0 {
        world
            .objects
            .add_components(&object_id, InstanceId(instance_id));
    }
    world
        .fence_regions
        .entry(region)
        .or_default()
        .push(object_id);
    world.geo.fences.add(FenceShape::new(
        object_id,
        x,
        y,
        z,
        width,
        length,
        instance_id,
        state.is_geodata_enabled(),
    ));
    broadcast_info(world, object_id);
    world.fences.insert(object_id);
    object_id
}

/// `Fence.sendInfo`: the fence, then each height copy.
pub(crate) fn send_info(world: &World, session: &ClientSession, object_id: i32) {
    for packet in info_packets(world, object_id) {
        session.send(packet);
    }
}

fn info_packets(world: &World, object_id: i32) -> Vec<Vec<u8>> {
    let (Some(f), Some(p)) = (
        world.objects.get_component::<Fence>(&object_id),
        world.objects.get_component::<Position>(&object_id),
    ) else {
        return Vec::new();
    };
    let at = (p.x, p.y, p.z);
    let state = f.state.client_id();
    std::iter::once(object_id)
        .chain(f.height_ids.iter().copied())
        .map(|id| server_packets::ex_colosseum_fence_info(id, state, at, f.width, f.length))
        .collect()
}

/// `WorldObject.broadcastInfo`: `sendInfo` to every player who can see it.
fn broadcast_info(world: &World, object_id: i32) {
    let packets = info_packets(world, object_id);
    let Some(region) = world
        .objects
        .get_component::<RegionCell>(&object_id)
        .map(|r| r.0)
    else {
        return;
    };
    broadcast::for_each_near_region_in(world, region, instance_of(world, object_id), |cs| {
        for p in &packets {
            cs.send(p.clone());
        }
    });
}

/// Whether `object_id` is a spawned fence (`obj instanceof Fence`).
pub(crate) fn is_fence(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Fence>(&object_id)
}

/// `Fence.setState`, then `broadcastInfo`.
pub(crate) fn set_state(world: &mut World, object_id: i32, state: FenceState) {
    let Some(f) = world.objects.get_component_mut::<Fence>(&object_id) else {
        return;
    };
    f.state = state;
    world
        .geo
        .fences
        .set_geodata(object_id, state.is_geodata_enabled());
    broadcast_info(world, object_id);
}

/// `Fence.deleteMe`: out of the world, then off the fence list.
pub(crate) fn delete_me(world: &mut World, object_id: i32) {
    decay_me(world, object_id);
    world.fences.remove(&object_id);
}

/// `Fence.decayMe`: the height copies deleted for the players who see it,
/// then `WorldObject.decayMe` (the fence's own `DeleteObject`, and out of
/// its regions).
fn decay_me(world: &mut World, object_id: i32) {
    let Some(region) = world
        .objects
        .get_component::<RegionCell>(&object_id)
        .map(|r| r.0)
    else {
        return;
    };
    let instance = instance_of(world, object_id);
    let heights = world
        .objects
        .get_component::<Fence>(&object_id)
        .map(|f| f.height_ids.clone())
        .unwrap_or_default();
    for id in heights {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::delete_object(id),
        );
    }
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::delete_object(object_id),
    );
    if let Some(ids) = world.fence_regions.get_mut(&region) {
        ids.retain(|&id| id != object_id);
    }
    world.geo.fences.remove(object_id);
    world.objects.despawn(&object_id);
}
