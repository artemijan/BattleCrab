use crate::game_loop::helpers::{instance_of, is_dead, send_sm_bare_to_player};
use crate::network::server_packets::sm_ids;
use crate::world::World;
/// Gather range for the leader's party (Java `isInsideRadius3D(npc, 1000)`).
const GATHER_RANGE: f64 = 1000.0;
pub(crate) fn maybe_distance_too_far(world: &World, player_object_id: i32) {
    send_sm_bare_to_player(
        world,
        player_object_id,
        sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
    );
}

pub fn near_leader(world: &World, leader: i32, member: i32) -> bool {
    if leader == member {
        return true;
    }
    crate::geo::distance::within_2d(world, leader, member, GATHER_RANGE)
}

/// Object ids of the online players standing in the lair zone.
pub fn players_in_lair_oids(world: &World, zone: i32) -> Vec<i32> {
    crate::game_loop::space::zones::players_in_zone(world, zone)
}

/// The first hero among `candidates`, by name — the one a boss calls out when
/// its `…RecognizeHero` switch is on.
pub(crate) fn first_hero_name(world: &World, candidates: &[i32]) -> Option<String> {
    candidates.iter().find_map(|&oid| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .filter(|p| p.is_hero)
            .map(|p| p.name.clone())
    })
}

/// A boss's `isInCombat()`: it holds hate on someone. (The port puts an NPC in
/// attack stance only when it swings; Java's `onEvtAttacked` does so on the
/// first blow taken, which is when the hate list fills.)
pub(crate) fn in_combat(world: &World, npc_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::npc::AggroList>(&npc_oid)
        .is_some_and(|a| !a.0.is_empty())
}

/// Every NPC standing in zone `zone_id` (Java `zone.getCharactersInside()`
/// filtered to NPCs); none when the zone is not in the table.
pub(crate) fn npcs_in_zone(world: &World, zone_id: i32) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(zone_id) else {
        return Vec::new();
    };
    world
        .npc_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| crate::game_loop::helpers::in_zone(world, *oid, zone))
        .collect()
}

/// Is the object inside a boss zone? Falls **open** when the zone table isn't
/// loaded (minimal test worlds) — the dist always carries these zones, so the
/// gates keyed on this never misfire in production.
pub(crate) fn in_boss_zone(world: &World, zone_id: i32, oid: i32) -> bool {
    let Some(pos) = world
        .objects
        .get_component::<crate::model::components::space::Position>(&oid)
    else {
        return false;
    };
    world
        .data
        .zone_data
        .by_id(zone_id)
        .is_none_or(|z| z.contains(pos.x, pos.y, pos.z))
}

/// The strict variant of [`in_boss_zone`]: a missing zone row counts as
/// **outside** — for the anti-exploit gates (Valakas' kill-from-outside rule)
/// where falling open would punish nobody but falling closed must not punish
/// everybody in a world that genuinely has the zone.
pub(crate) fn in_boss_zone_strict(world: &World, zone_id: i32, oid: i32) -> bool {
    let Some(pos) = world
        .objects
        .get_component::<crate::model::components::space::Position>(&oid)
    else {
        return false;
    };
    world
        .data
        .zone_data
        .by_id(zone_id)
        .is_some_and(|z| z.contains(pos.x, pos.y, pos.z))
}

/// The `npc_id`s alive in the open world (no instance).
pub(crate) fn living_npcs(world: &World, npc_id: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc_id).to_vec();
    all.retain(|&n| instance_of(world, n) == 0 && !is_dead(world, n));
    all
}

/// The first of [`living_npcs`].
pub(crate) fn living_npc(world: &World, npc_id: i32) -> Option<i32> {
    world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .find(|&oid| instance_of(world, oid) == 0 && !is_dead(world, oid))
}
