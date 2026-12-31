use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use bevy_ecs::component::Component;
use data::fence_data::{FenceState, FenceTemplate};
use data::model::components::space::{InstanceId, Position, RegionCell};
use data::model::region::region_of;
use geo::fences::FenceShape;
use network::server_packets as sp;

#[derive(Debug, Clone, Component)]
pub(crate) struct Fence {
    pub name: String,
    pub width: i32,
    pub length: i32,
    pub state: FenceState,
    pub upper: Vec<i32>,
}

pub(crate) fn spawn_all(world: &mut World) {
    for t in world.data.fences.fences.clone() {
        spawn(world, t, 0);
    }
}

fn next_id(world: &mut World) -> i32 {
    world.next_npc_object_id += 1;
    world.next_npc_object_id - 1
}

pub(crate) fn spawn(world: &mut World, t: FenceTemplate, instance: i32) -> i32 {
    let oid = next_id(world);
    let upper = (1..t.height).map(|_| next_id(world)).collect();
    let region = region_of(t.x, t.y, t.z);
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
    world.static_regions.insert(region, oid);
    world.fences.push(oid);
    apply(world, oid);
    oid
}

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
            min: (at.x.saturating_sub(w), at.y.saturating_sub(l)),
            max: (at.x.saturating_add(w), at.y.saturating_add(l)),
            z: at.z,
        });
    } else {
        world.geo.fences.open(oid);
    }
    for packet in description(world, oid) {
        broadcast::broadcast_near_region_in(world, region_of(at.x, at.y, at.z), instance, &packet);
    }
}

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

/// The fences stacked on top have object ids of their own, which the client
/// must be told to forget too.
pub(crate) fn ids(world: &World, oid: i32) -> Vec<i32> {
    let upper = world
        .objects
        .get_component::<Fence>(&oid)
        .map_or_default(|f| f.upper.as_slice());
    std::iter::once(oid).chain(upper.iter().copied()).collect()
}

pub(crate) fn set_state(world: &mut World, oid: i32, state: FenceState) {
    world.comp_edit(oid, |fence: &mut Fence| fence.state = state);
    apply(world, oid);
}

pub(crate) fn remove(world: &mut World, oid: i32) {
    let Some(at) = maybe_position(world, oid) else {
        return;
    };
    let region = region_of(at.x, at.y, at.z);
    let instance = helpers::instance_of(world, oid);
    for id in ids(world, oid) {
        broadcast::broadcast_near_region_in(world, region, instance, &sp::delete_object(id));
    }
    world.geo.fences.open(oid);
    world.static_regions.remove(&region, oid);
    world.fences.retain(|&id| id != oid);
    world.objects.despawn(&oid);
}
