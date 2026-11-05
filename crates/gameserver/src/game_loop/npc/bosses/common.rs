use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::network::server_packets::sm_ids;
use crate::world::World;
pub(crate) fn maybe_distance_too_far(world: &World, player_object_id: i32) {
    send_sm_bare_to_player(
        world,
        player_object_id,
        sm_ids::DISTANCE_TOO_FAR_CASTING_CANCELLED,
    );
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
