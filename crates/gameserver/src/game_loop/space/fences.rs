//! Fences — the port of `Fence` and the living half of `FenceData`: a
//! rectangle of up to three fences on top of each other that shows itself,
//! and while closed bars the way and the view ([`crate::geo::fences`]). One
//! stands from the start (`FenceData.xml`); a GM puts up others
//! (`//addfence`, `game_loop::admin::fences`).
//!
//! They sit in `World.static_regions` beside the static objects.
//!
//! Java bugs fixed here (docs/PLAN_SALVATION.md, **F267**): the upper fences
//! have object ids of their own, which nobody is told to forget when they
//! walk away. What a closed fence bars: see `geo::fences`.

use crate::data::fence_data::{FenceState, FenceTemplate};
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::geo::fences::FenceShape;
use crate::model::components::space::{InstanceId, Position, RegionCell};
use crate::network::server_packets as sp;
use crate::world::{World, region_of};
use bevy_ecs::component::Component;

#[derive(Debug, Clone, Component)]
pub(crate) struct Fence {
    /// Empty for a GM's.
    pub name: String,
    pub width: i32,
    pub length: i32,
    pub state: FenceState,
    /// `_heightFences`: the object ids of those on top.
    pub upper: Vec<i32>,
}

/// `FenceData.load`.
pub(crate) fn spawn_all(world: &mut World) {
    for t in world.data.fences.fences.clone() {
        spawn(world, t, 0);
    }
}

fn next_id(world: &mut World) -> i32 {
    world.next_npc_object_id += 1;
    world.next_npc_object_id - 1
}

/// `FenceData.spawnFence`.
pub(crate) fn spawn(world: &mut World, t: FenceTemplate, instance: i32) -> i32 {
    let oid = next_id(world);
    let upper = (1..t.height).map(|_| next_id(world)).collect();
    let region = region_of(t.x, t.y);
    world.objects.spawn(
        oid,
        (
            Fence {
                name: t.name,
                width: t.width,
                length: t.length,
                state: t.state,
                upper,
            },
            Position {
                x: t.x,
                y: t.y,
                z: t.z,
                heading: 0,
            },
            RegionCell(region),
        ),
    );
    if instance != 0 {
        world.objects.add_components(&oid, InstanceId(instance));
    }
    world.static_regions.entry(region).or_default().push(oid);
    world.fences.push(oid);
    apply(world, oid);
    oid
}

/// Bars the way or not, and shows everyone near.
fn apply(world: &World, oid: i32) {
    let (Some(fence), Some(at)) = (
        world.objects.get_component::<Fence>(&oid),
        maybe_position(world, oid),
    ) else {
        return;
    };
    let instance = helpers::instance_of(world, oid);
    if fence.state.blocks() {
        let (w, l) = (fence.width / 2, fence.length / 2);
        world.geo.fences.close(FenceShape {
            object_id: oid,
            instance,
            min: (at.x - w, at.y - l),
            max: (at.x + w, at.y + l),
            z: at.z,
        });
    } else {
        world.geo.fences.open(oid);
    }
    for packet in description(world, oid) {
        broadcast::broadcast_near_region_in(world, region_of(at.x, at.y), instance, &packet);
    }
}

/// `Fence.sendInfo`; empty for anything else.
pub(crate) fn description(world: &World, oid: i32) -> Vec<Vec<u8>> {
    let (Some(fence), Some(at)) = (
        world.objects.get_component::<Fence>(&oid),
        maybe_position(world, oid),
    ) else {
        return Vec::new();
    };
    ids(world, oid)
        .into_iter()
        .map(|id| {
            sp::ex_colosseum_fence_info(
                id,
                fence.state,
                (at.x, at.y, at.z),
                fence.width,
                fence.length,
            )
        })
        .collect()
}

/// What the client knows a static object by: a fence also by those on top.
pub(crate) fn ids(world: &World, oid: i32) -> Vec<i32> {
    let upper = world
        .objects
        .get_component::<Fence>(&oid)
        .map(|f| f.upper.as_slice())
        .unwrap_or_default();
    std::iter::once(oid).chain(upper.iter().copied()).collect()
}

/// `Fence.setState`.
pub(crate) fn set_state(world: &mut World, oid: i32, state: FenceState) {
    if let Some(fence) = world.objects.get_component_mut::<Fence>(&oid) {
        fence.state = state;
    }
    apply(world, oid);
}

/// `Fence.deleteMe`.
pub(crate) fn remove(world: &mut World, oid: i32) {
    let Some(at) = maybe_position(world, oid) else {
        return;
    };
    let region = region_of(at.x, at.y);
    let instance = helpers::instance_of(world, oid);
    for id in ids(world, oid) {
        broadcast::broadcast_near_region_in(world, region, instance, &sp::delete_object(id));
    }
    world.geo.fences.open(oid);
    if let Some(ids) = world.static_regions.get_mut(&region) {
        ids.retain(|&id| id != oid);
    }
    world.fences.retain(|&id| id != oid);
    world.objects.despawn(&oid);
}
