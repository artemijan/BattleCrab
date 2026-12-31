//! Broadcast helpers over regions and onlookers.

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
/// `World.forEachVisibleObject`: only players whose world region is in the
/// broadcaster's 3×3×3 surrounding-region block **and same instance** receive it.
pub(crate) fn broadcast_to_others(world: &World, from_object_id: i32, packet: &[u8]) {
    // The packet is copied into `Bytes` once and refcounted from there, instead
    // of `to_vec()`-ing it per recipient — a crowded region turned one
    // broadcast into dozens of allocations on the game thread.
    broadcast_to_others_shared(
        world,
        from_object_id,
        &bytes::Bytes::copy_from_slice(packet),
    );
}

/// [`broadcast_to_others`] for a payload already in `Bytes` —
/// `broadcast_including_self` shares one buffer between the self-send and the
/// onlookers instead of copying the packet twice.
fn broadcast_to_others_shared(world: &World, from_object_id: i32, shared: &bytes::Bytes) {
    use data::model::components::space::RegionCell;
    let Some(from) = world.objects.get_component::<RegionCell>(&from_object_id) else {
        return;
    };
    let from_region = from.0;
    let from_instance = instance_of(world, from_object_id);
    // The 3×3×3 block *is* the recipient set, so walk the region index rather
    // than every connected client. Indexed players without a session (the
    // unattended shops) simply resolve to no client and are skipped, which is
    // what the old session scan did by never seeing them.
    for other_id in world.players_visible_from(from_region) {
        if other_id == from_object_id {
            continue;
        }
        send_if_in_instance(world, other_id, from_instance, shared);
    }
}

/// Sends the shared packet to the player's client, if they are in `instance`.
fn send_if_in_instance(world: &World, player: i32, instance: i32, shared: &bytes::Bytes) {
    if instance_of(world, player) != instance {
        return;
    }
    if let Some(session) = world.clients.session_of_player(player) {
        session.send(shared.clone());
    }
}

/// Send `packet` to every in-game player in `instance` whose region cell is
/// adjacent to `region` — the broadcast shape for NPC-originated packets (Java
/// `Npc.broadcastPacket`; NPCs never hold a session, so there is no self/others
/// split), scoped to the source's instance so instanced content stays private
/// (G27). `broadcast_near_region` is this with the overworld (instance 0).
pub(crate) fn broadcast_near_region_in(
    world: &World,
    region: data::model::region::RegionKey,
    instance: i32,
    packet: &[u8],
) {
    // One `Bytes` for the whole block; see `broadcast_to_others`.
    let shared = bytes::Bytes::copy_from_slice(packet);
    for oid in world.players_visible_from(region) {
        send_if_in_instance(world, oid, instance, &shared);
    }
}

/// [`broadcast_near_region_in`] fixed to the overworld (instance 0) — the shape
/// for NPC packets that only ever originate in the open world (boats, fishing,
/// cursed weapons, town social actions, …).
pub(crate) fn broadcast_near_region(
    world: &World,
    region: data::model::region::RegionKey,
    packet: &[u8],
) {
    broadcast_near_region_in(world, region, 0, packet);
}

/// Send `packet` to a player's own client (if still connected) and every
/// player that can see them — Java `Creature.broadcastPacket(packet)` with
/// `includeSelf == true`.
pub(crate) fn broadcast_including_self(world: &World, object_id: i32, packet: &[u8]) {
    // One `Bytes` for the mover and every onlooker alike.
    let shared = bytes::Bytes::copy_from_slice(packet);
    if let Some(client_id) = client_for_player(world, object_id)
        && let Some(cs) = world.clients.get(&client_id)
    {
        cs.send(shared.clone());
    }
    broadcast_to_others_shared(world, object_id, &shared);
}

/// Broadcast to every player in the 3×3×3 region block around `object_id`, in
/// the object's own instance: an NPC's line, an HP bar, a movement stop. A no-op for an object with no region (left
/// the world mid-task).
pub(crate) fn broadcast_from(world: &World, object_id: i32, packet: &[u8]) {
    if let Some(region) = region_cell_of(world, object_id) {
        broadcast_near_region_in(world, region, instance_of(world, object_id), packet);
    }
}
