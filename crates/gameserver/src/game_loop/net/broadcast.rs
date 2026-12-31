use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
pub(crate) fn broadcast_to_others(world: &World, from_object_id: i32, packet: &[u8]) {
    broadcast_to_others_shared(
        world,
        from_object_id,
        &bytes::Bytes::copy_from_slice(packet),
    );
}

fn broadcast_to_others_shared(world: &World, from_object_id: i32, shared: &bytes::Bytes) {
    use data::model::components::space::RegionCell;
    let Some(from) = world.objects.get_component::<RegionCell>(&from_object_id) else {
        return;
    };
    let from_region = from.0;
    let from_instance = instance_of(world, from_object_id);
    for other_id in world.players_visible_from(from_region) {
        if other_id == from_object_id {
            continue;
        }
        send_if_in_instance(world, other_id, from_instance, shared);
    }
}

fn send_if_in_instance(world: &World, player: i32, instance: i32, shared: &bytes::Bytes) {
    if instance_of(world, player) != instance {
        return;
    }
    if let Some(session) = world.clients.session_of_player(player) {
        session.send(shared.clone());
    }
}

pub(crate) fn broadcast_near_region_in(
    world: &World,
    region: data::model::region::RegionKey,
    instance: i32,
    packet: &[u8],
) {
    let shared = bytes::Bytes::copy_from_slice(packet);
    for oid in world.players_visible_from(region) {
        send_if_in_instance(world, oid, instance, &shared);
    }
}

pub(crate) fn broadcast_near_region(
    world: &World,
    region: data::model::region::RegionKey,
    packet: &[u8],
) {
    broadcast_near_region_in(world, region, 0, packet);
}

pub(crate) fn broadcast_including_self(world: &World, object_id: i32, packet: &[u8]) {
    let shared = bytes::Bytes::copy_from_slice(packet);
    if let Some(client_id) = client_for_player(world, object_id)
        && let Some(cs) = world.clients.get(&client_id)
    {
        cs.send(shared.clone());
    }
    broadcast_to_others_shared(world, object_id, &shared);
}

pub(crate) fn broadcast_from(world: &World, object_id: i32, packet: &[u8]) {
    if let Some(region) = region_cell_of(world, object_id) {
        broadcast_near_region_in(world, region, instance_of(world, object_id), packet);
    }
}
