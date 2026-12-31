use crate::game_loop::helpers;
use commons::number::ToNumber;
use data::model::components;

use data::model::Player;
use geo::worker::{PathEvent, PathRequest};

use crate::game_loop::world::World;
use data::model::movement::GeoPath;
use network::server_packets;

use super::{is_moving, maybe_position, reported, set_position_heading, stop_move_at};
use crate::game_loop::net::broadcast;
use data::model;

/// In a water zone outside a castle. Not the same as `Speeds::swimming`: a
/// player in a castle moat swims at swim speed but moves under geodata.
pub(crate) fn is_in_water(world: &World, object_id: i32) -> bool {
    if !world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .is_some_and(|s| s.swimming)
    {
        return false;
    }
    let Some(pos) = world
        .objects
        .get_component::<components::space::Position>(&object_id)
    else {
        return false;
    };
    !world.data.zone_data.in_castle_zone(pos.x, pos.y, pos.z)
}

pub(crate) fn intention_move_to(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    target: (i32, i32, i32),
) {
    world
        .objects
        .add_components(&object_id, components::combat::MoveToIntent);
    crate::game_loop::social::couple_action::on_intention(world, object_id, false);
    crate::game_loop::character::sit_stand::on_move_intention(world, object_id);
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if let Some(s) = world
        .objects
        .get_component_mut::<components::space::MoveToPawnState>(&object_id)
    {
        s.offset = 0;
    }
    let (mut target_x, mut target_y, mut target_z) = target;
    // The 9900-unit click limit is checked in the packet handler only, not for
    // queued, GM or effect-driven walks.
    let mut dx = f64::from(target_x - cur.x);
    let mut dy = f64::from(target_y - cur.y);
    let mut distance = (dx * dx + dy * dy).sqrt();

    // Flying and swimming movers take no geodata checks and no pathfinding, or
    // every flight click is snapped to the terrain.
    let is_flying = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying);
    let in_water = is_in_water(world, object_id);
    let floating = is_flying || in_water;
    let cursor_key = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.cursor_key_movement);

    // A swim click is cut to the first 700 units so the client can keep up.
    if in_water && distance > 700.0 {
        let divider = 700.0 / distance;
        let dz = f64::from(target_z - cur.z);
        target_x = cur.x + (divider * dx).to_i32();
        target_y = cur.y + (divider * dy).to_i32();
        target_z = cur.z + (divider * dz).to_i32();
        dx = f64::from(target_x - cur.x);
        dy = f64::from(target_y - cur.y);
        distance = (dx * dx + dy * dy).sqrt();
    }

    let (original_x, original_y, original_z) = (target_x, target_y, target_z);
    let original_distance = distance;
    if world.path_finding > 0 && !floating && !cursor_key {
        let gtx = world.geo.get_geo_x(original_x);
        let gty = world.geo.get_geo_y(original_y);
        let mut same_cell = false;
        if let Some(mv) = world
            .objects
            .get_component_mut::<components::space::Movement>(&object_id)
            && let Some(gp) = &mv.0.geo_path
            && gp.has_next()
        {
            same_cell = gp.gtx == gtx && gp.gty == gty;
            if !same_cell {
                mv.0.geo_path = None;
            }
        }
        if same_cell {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_action_failed(world, cid);
            }
            return;
        }
    }

    // No destination correction for clicks over 3000 units or for intentional
    // falls (drop over 300 within 300).
    if world.path_finding > 0
        && !floating
        && !cursor_key
        && distance <= 3000.0
        && !(cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, _) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        target_x = vx;
        target_y = vy;
        dx = f64::from(target_x - cur.x);
        dy = f64::from(target_y - cur.y);
        distance = (dx * dx + dy * dy).sqrt();
    }

    if world.path_finding > 0 && !floating && !cursor_key && (original_distance - distance) > 30.0 {
        let seq = world.next_path_seq();
        world
            .objects
            .add_components(&object_id, components::space::PathWait { seq });
        let _ = world.path.send(PathRequest {
            seq,
            client_id,
            object_id,
            from: (cur.x, cur.y, cur.z),
            to: (original_x, original_y, original_z),
            playable: true,
            attackable: false,
            instance: crate::game_loop::helpers::instance_of(world, object_id),
        });
        return;
    }

    // A playable's direct walk under 3000 units takes the geodata floor z too,
    // even with pathfinding off.
    let in_vehicle = world
        .objects
        .has_component::<data::model::boat::InVehicle>(&object_id);
    if !(floating
        || cursor_key
        || in_vehicle
        || distance >= 3000.0
        || cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, vz) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        target_x = vx;
        target_y = vy;
        target_z = vz;
        dx = f64::from(target_x - cur.x);
        dy = f64::from(target_y - cur.y);
        distance = (dx * dx + dy * dy).sqrt();
    }

    // A straight up or down flight click has no horizontal distance and must
    // still go through.
    if distance < 1.0 && !(is_flying && target_z != cur.z) {
        helpers::send_action_failed(world, client_id);
        return;
    }

    start_move(
        world,
        client_id,
        object_id,
        cur,
        (target_x, target_y, target_z),
        None,
    );
}

pub(crate) fn handle_path_result(world: &mut World, ev: PathEvent) {
    let PathEvent {
        seq,
        client_id,
        object_id,
        to,
        path,
    } = ev;
    match world
        .objects
        .get_component::<components::space::PathWait>(&object_id)
    {
        Some(w) if w.seq == seq => {}
        _ => return,
    }
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);

    // NPCs share this reply path and have no client, so client-facing sends are
    // gated on being a player.
    let is_player = world.objects.has_component::<Player>(&object_id);

    let is_dead = helpers::is_dead(world, object_id);
    if world
        .objects
        .has_component::<components::combat::Casting>(&object_id)
        || is_dead
    {
        if is_player {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    let Some(cur) = maybe_position(world, object_id) else {
        return;
    };

    // With no path the move is not refused: a playable walks up to the last
    // reachable point, an NPC goes straight to the destination off the geodata.
    let points = match path {
        Some(p) if p.len() > 1 => p,
        _ => {
            if !is_player {
                crate::game_loop::npc::ai::movement::npc_no_path_move(world, object_id, to);
                return;
            }
            if crate::game_loop::combat::take_chase_path_reply(world, object_id, to, false) {
                return;
            }
            let (dx, dy) = (f64::from(to.0 - cur.x), f64::from(to.1 - cur.y));
            let distance = (dx * dx + dy * dy).sqrt();
            if distance >= 3000.0 || (cur.z - to.2 > 300 && distance < 300.0) {
                helpers::send_action_failed(world, client_id);
                return;
            }
            let (vx, vy, vz) = world
                .geo_of(object_id)
                .get_valid_location(cur.x, cur.y, cur.z, to.0, to.1, to.2);
            let (wx, wy) = (f64::from(vx - cur.x), f64::from(vy - cur.y));
            if (wx * wx + wy * wy).sqrt() < 1.0 {
                helpers::send_action_failed(world, client_id);
                return;
            }
            start_move(world, client_id, object_id, cur, (vx, vy, vz), None);
            return;
        }
    };

    if !is_player
        && let Some(ai) = world
            .objects
            .get_component_mut::<data::model::npc::NpcAi>(&object_id)
    {
        ai.pawn_offset = 0;
    }
    if is_player {
        crate::game_loop::combat::take_chase_path_reply(world, object_id, to, true);
    }
    let first = points[0];
    let geo_path = GeoPath {
        points,
        index: 0,
        accurate_tx: to.0,
        accurate_ty: to.1,
        gtx: world.geo.get_geo_x(to.0),
        gty: world.geo.get_geo_y(to.1),
    };
    start_move(world, client_id, object_id, cur, first, Some(geo_path));
}

pub(crate) fn start_move(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    dest: (i32, i32, i32),
    geo_path: Option<GeoPath>,
) {
    let (target_x, target_y, target_z) = dest;
    let dx = f64::from(target_x - cur.x);
    let dy = f64::from(target_y - cur.y);
    let mut distance = (dx * dx + dy * dy).sqrt();
    let floating = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying)
        || is_in_water(world, object_id);
    if floating {
        let dz = f64::from(target_z - cur.z);
        distance = (distance * distance + dz * dz).sqrt();
    }
    let (start_x, start_y, start_z) = (cur.x, cur.y, cur.z);
    let heading = model::movement::calculate_heading(dx, dy);
    let Some(speed) = crate::game_loop::space::position::move_speed(world, object_id) else {
        return;
    };
    let total_ticks = if speed > 0.0 {
        (10.0 * distance / speed).to_u64()
    } else {
        0
    };
    let start_tick = world.tick;

    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    world.objects.add_components(
        &object_id,
        components::space::Movement(model::movement::MoveData {
            start_x,
            start_y,
            start_z,
            dest_x: target_x,
            dest_y: target_y,
            dest_z: target_z,
            start_tick,
            total_ticks,
            speed,
            geo_path,
            progress: None,
            last_broadcast_tick: Some(start_tick),
        }),
    );
    crate::game_loop::combat::arm_arrived_revalidate(world, object_id, total_ticks);

    let move_pkt = server_packets::move_to_location(
        object_id,
        (target_x, target_y, target_z),
        (start_x, start_y, start_z),
    );
    if world.objects.has_component::<Player>(&object_id) {
        helpers::send_to_client(world, client_id, move_pkt.clone());
    }
    broadcast::broadcast_to_others(world, object_id, &move_pkt);
}

/// The client reports its move is blocked. A `MOVE_TO` or CAST intention ends at
/// the server's position; only other intentions take the client's point. A
/// standing player is never moved, so the packet cannot place a character
/// anywhere.
pub(crate) fn handle_cannot_move_anymore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some([x, y, z, heading]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    let cast = matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id)
            .map(|i| i.0),
        Some(data::model::PlayerIntent::Cast { .. })
    );
    if cast || is_move_to_intention(world, object_id) {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
    }

    if !is_moving(world, object_id) {
        return;
    }
    let sliding = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.blink_active);
    let verdict = if sliding {
        Err("sliding")
    } else if !reported::Z_RANGE.contains(&z) {
        Err("abnormal z")
    } else {
        reported::accept(world, object_id, (x, y, z))
    };
    if let Err(reason) = verdict {
        world
            .objects
            .remove_component::<components::space::PathWait>(&object_id);
        stop_move_at(world, object_id, None);
        if !sliding {
            crate::game_loop::client::dispatch::report_refused(
                world,
                client_id,
                "stop position",
                &format!("Character {object_id} stopped at ({x}, {y}, {z}): {reason}"),
            );
        }
        return;
    }
    let z = reported::grounded_z(world, object_id, (x, y, z));
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursor_key_movement = false;
    }
    set_position_heading(world, object_id, (x, y, z), heading);
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::stop_move(object_id, x, y, z, heading),
    );
}

pub(crate) fn is_move_to_intention(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<components::combat::MoveToIntent>(&object_id)
        && !world
            .objects
            .has_component::<components::combat::Intent>(&object_id)
        && !world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
}

/// The stopped position here is the seat offset on the boat, not a world point;
/// the boat id is checked so a forged packet cannot re-seat a player.
pub(crate) fn handle_cannot_move_anymore_in_vehicle(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    use data::model::boat::InVehicle;
    let mut r = commons::network::PacketReader::new(body);
    let Some([boat_id, x, y, z, heading]) = r.read_i32_array::<5>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let aboard = world
        .objects
        .get_component::<InVehicle>(&object_id)
        .is_some_and(|v| v.boat_object_id == boat_id)
        && world
            .objects
            .has_component::<data::model::boat::Boat>(&boat_id);
    if !aboard {
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<InVehicle>(&object_id) {
        v.seat_x = x;
        v.seat_y = y;
        v.seat_z = z;
    }
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::stop_move_in_vehicle(object_id, boat_id, (x, y, z), heading),
    );
}
