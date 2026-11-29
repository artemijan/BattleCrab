//! Broadcast helpers over regions and onlookers.
//!
//! These are Java's `Creature.broadcastPacket` and `World.broadcastTo*`,
//! which mark the packet `sendInBroadcast`: it is written once, for whichever
//! recipient comes first, and every other recipient gets those bytes. A
//! system message, npc say or screen message the first recipient reads in
//! another language therefore reaches all of them in it ([`Shared`]). The
//! port takes the first in iteration order.

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::position::region_cell_of;
use crate::session::ClientSession;
use crate::world::World;

/// A `sendInBroadcast` packet: built once, written for its first recipient.
pub(crate) struct Shared {
    body: bytes::Bytes,
    written: Option<bytes::Bytes>,
}

impl Shared {
    pub(crate) fn new(packet: &[u8]) -> Self {
        Self {
            body: bytes::Bytes::copy_from_slice(packet),
            written: None,
        }
    }

    /// Queue the packet for `cs`, as the first recipient's write.
    pub(crate) fn send(&mut self, cs: &ClientSession) {
        let body = &self.body;
        let bytes = self
            .written
            .get_or_insert_with(|| cs.localise(body.clone()))
            .clone();
        cs.send_as_is(bytes);
    }
}
/// `World.forEachVisibleObject`: only players whose world region is in the
/// broadcaster's 3×3×3 surrounding-region block **and same instance** receive it.
pub(crate) fn broadcast_to_others(world: &World, from_object_id: i32, packet: &[u8]) {
    // The packet is copied into `Bytes` once and refcounted from there, instead
    // of `to_vec()`-ing it per recipient — a crowded region turned one
    // broadcast into dozens of allocations on the game thread.
    broadcast_to_others_shared(world, from_object_id, &mut Shared::new(packet));
}

/// [`broadcast_to_others`] for a payload already in `Bytes` —
/// `broadcast_including_self` shares one buffer between the self-send and the
/// onlookers instead of copying the packet twice.
fn broadcast_to_others_shared(world: &World, from_object_id: i32, shared: &mut Shared) {
    use crate::model::components::space::RegionCell;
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
        if instance_of(world, other_id) != from_instance {
            continue;
        }
        if let Some(cs) = world.clients.session_of_player(other_id) {
            shared.send(cs);
        }
    }
}
/// Send `packet` to every in-game player in `instance` whose region cell is
/// adjacent to `region` — the broadcast shape for NPC-originated packets (Java
/// `Npc.broadcastPacket`; NPCs never hold a session, so there is no self/others
/// split), scoped to the source's instance so instanced content stays private
/// (G27). `broadcast_near_region` is this with the overworld (instance 0).
pub(crate) fn broadcast_near_region_in(
    world: &World,
    region: crate::world::Region,
    instance: i32,
    packet: &[u8],
) {
    // One `Bytes` for the whole block; see `broadcast_to_others`.
    let mut shared = Shared::new(packet);
    for_each_near_region_in(world, region, instance, |cs| shared.send(cs));
}

/// The clients [`broadcast_near_region_in`] sends to, in its order.
pub(crate) fn for_each_near_region_in(
    world: &World,
    region: crate::world::Region,
    instance: i32,
    mut f: impl FnMut(&ClientSession),
) {
    for oid in world.players_visible_from(region) {
        if instance_of(world, oid) != instance {
            continue;
        }
        if let Some(cs) = world.clients.session_of_player(oid) {
            f(cs);
        }
    }
}

/// [`broadcast_near_region_in`] fixed to the overworld (instance 0) — the shape
/// for NPC packets that only ever originate in the open world (boats, fishing,
/// cursed weapons, town social actions, …).
pub(crate) fn broadcast_near_region(world: &World, region: crate::world::Region, packet: &[u8]) {
    broadcast_near_region_in(world, region, 0, packet);
}

/// Send `packet` to a player's own client (if still connected) and every
/// player that can see them — Java `Creature.broadcastPacket(packet)` with
/// `includeSelf == true`.
pub(crate) fn broadcast_including_self(world: &World, object_id: i32, packet: &[u8]) {
    // One `Bytes` for the mover and every onlooker alike; the mover is
    // written first.
    let mut shared = Shared::new(packet);
    if let Some(client_id) = client_for_player(world, object_id)
        && let Some(cs) = world.clients.get(&client_id)
    {
        shared.send(cs);
    }
    broadcast_to_others_shared(world, object_id, &mut shared);
}

/// Broadcast to every player in the 3×3×3 region block around `object_id`
/// who shares its instance — the players who can see it. A no-op for an
/// object with no region (left the world mid-task).
pub(crate) fn broadcast_from(world: &World, object_id: i32, packet: &[u8]) {
    if let Some(region) = region_cell_of(world, object_id) {
        broadcast_near_region_in(world, region, instance_of(world, object_id), packet);
    }
}
