//! Moving toward a point: the move intention, the pathfinding result,
//! starting the move and arriving or being blocked.

use crate::game_loop::helpers;
use data::model::components;

use data::model::Player;
use geo::worker::{PathEvent, PathRequest};

use crate::game_loop::world::World;
use data::model::movement::GeoPath;
use network::server_packets;

use super::{is_moving, maybe_position, reported, set_position_heading, stop_move_at};
use crate::game_loop::net::broadcast;
use data::model;

/// Java `Creature.moveToLocation`'s `isInWater` local:
/// `isInsideZone(ZoneId.WATER) && !isInsideZone(ZoneId.CASTLE)`. **Not** the
/// same predicate as [`Speeds::swimming`] — the speed branch has no castle
/// exception, so a player in a castle moat swims at swim speed but still moves
/// under geodata. Nor is it `Player.isInWater()`, which in Java means "the
/// drowning task is running" (see [`crate::game_loop::space::water`]).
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

/// The movement pipeline behind the intention gates — geodata clamping,
/// path-worker handoff, or a straight move (`Creature.moveToLocation`'s
/// body). Entered from the move packet handler and from the queued-move
/// replay when a cast stops.
pub(crate) fn intention_move_to(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    target: (i32, i32, i32),
) {
    // `changeIntention(MOVE_TO, loc)`, ahead of the walk: a refused or
    // pathless walk still leaves the intention MOVE_TO.
    world
        .objects
        .add_components(&object_id, components::combat::MoveToIntent);
    crate::game_loop::social::couple_action::on_intention(world, object_id, false);
    crate::game_loop::character::sit_stand::on_move_intention(world, object_id);
    // `AbstractAI.moveTo`: `if (!_actor.isMovementDisabled())` walks, else
    // `clientActionFailed()` — a rooted player keeps the MOVE_TO intention and
    // gets no `StopMove`.
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `AbstractAI.moveTo`: `_clientMovingToPawnOffset = 0` (the pawn kept).
    if let Some(s) = world
        .objects
        .get_component_mut::<components::space::MoveToPawnState>(&object_id)
    {
        s.offset = 0;
    }
    let (mut target_x, mut target_y, mut target_z) = target;
    // The 9900-unit click limit is `MoveToLocation`'s, checked in the packet
    // handler: a queued move, a GM `//move_to` and an effect-driven walk go
    // through `setIntention(MOVE_TO)` without it.
    let mut dx = (target_x - cur.x) as f64;
    let mut dy = (target_y - cur.y) as f64;
    let mut distance = (dx * dx + dy * dy).sqrt();

    // Java `Creature.moveToLocation` gates the whole geodata section on
    // `!_isFlying && !isInWater` (`isInWater` = WATER zone, minus castle
    // moats): a wyvern rider or swimmer moves in a straight 3D line — no
    // destination clamp, no pathfinder, no "no path found" abort. Without
    // this exemption every flight click was snapped back to the terrain.
    let is_flying = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying);
    let in_water = is_in_water(world, object_id);
    let floating = is_flying || in_water;
    // A keyboard walk takes no geodata either: `stop_at_obstacles` holds it
    // back by the way ahead instead.
    let cursor_key = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.cursor_key_movement);

    // "Make water move short and use no geodata checks for swimming chars
    // distance in a click can easily be over 3000." A swim click is cut to the
    // first 700 units of the ray (all three axes scaled), so a long-range click
    // underwater becomes a series of short legs the client can keep up with
    // instead of one unverified 3000-unit glide.
    if in_water && distance > 700.0 {
        let divider = 700.0 / distance;
        let dz = (target_z - cur.z) as f64;
        target_x = cur.x + (divider * dx) as i32;
        target_y = cur.y + (divider * dy) as i32;
        target_z = cur.z + (divider * dz) as i32;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // GEODATA MOVEMENT CHECKS AND PATHFINDING (`Creature.moveToLocation`).
    let (original_x, original_y, original_z) = (target_x, target_y, target_z);
    let original_distance = distance;
    if world.path_finding > 0 && !floating && !cursor_key {
        // A re-click onto the geo cell we're already pathing to is ignored;
        // a click elsewhere abandons route following on the in-flight move
        // (Java `isOnGeodataPath()` → same gtx/gty return / index = -1).
        // The ignored re-click answers `ActionFailed` (a player's only).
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

    // Java skips the destination correction for far clicks (> 3000: "should
    // be able to click far away and move") and for intentional falls
    // ((curZ - z) > 300 with distance < 300).
    if world.path_finding > 0
        && !floating
        && !cursor_key
        && distance <= 3000.0
        && !(cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, _) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        // Java's first `getValidLocation` keeps a player's z (`if
        // (!isPlayer()) z = destination.getZ()`); the direct move's second
        // one below takes the geodata's z.
        target_x = vx;
        target_y = vy;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // The clamp shortened the move by > 30 units — hand the original
    // destination to the path worker; the move starts (or fails with
    // ActionFailed) in `handle_path_result` when the reply lands.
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

    // "Verify destination when using mouse movement and no path is found":
    // a playable's direct walk under 3000 units (not from a vehicle, not an
    // intentional fall) takes `getValidLocation`'s x, y **and z** — the
    // geodata floor, where the clamp above kept the client's z. Java runs it
    // whatever `PATHFINDING` says.
    let in_vehicle = world
        .objects
        .has_component::<data::model::boat::InVehicle>(&object_id);
    if !floating
        && !cursor_key
        && !in_vehicle
        && distance < 3000.0
        && !(cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, vz) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        target_x = vx;
        target_y = vy;
        target_z = vz;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // Java: `(distance < 1) && (Config.PATHFINDING > 0 || isPlayable())` —
    // a fully clamped-away (or degenerate) move is canceled. Exception:
    // `verticalMovementOnly` (flying, dx=dy=0, dz≠0) sets `distance = |dz|`
    // first, so a straight up/down flight click goes through.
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

/// The path worker's reply (`geo::worker::PathEvent`): start the route move,
/// or tell the player the click leads nowhere. Java reaches the same two
/// outcomes inline in `Creature.moveToLocation` ("if found" / "No path
/// found" + ActionFailed); the extra liveness re-checks cover state changes
/// during the round-trip, which the synchronous Java flow can't see.
pub(crate) fn handle_path_result(world: &mut World, ev: PathEvent) {
    let PathEvent {
        seq,
        client_id,
        object_id,
        to,
        path,
    } = ev;
    // Stale reply: the player left, or clicked again (newer seq) — drop it.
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

    // NPCs share this reply path as of G21 and have no client, so every
    // client-facing send is gated on the mover actually being a player rather
    // than on `client_id` (which would be a sentinel for an NPC).
    let is_player = world.objects.has_component::<Player>(&object_id);

    // Move gates re-checked after the round-trip (same set as the click).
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

    // Java `found = (geoPath != null) && (geoPath.size() > 1)`. With no path
    // Java no longer refuses the move ("Tested at retail on October 21st
    // 2024"): it goes back to the original destination, and the "Verify
    // destination" block clamps a playable's walk under 3000 units (not an
    // intentional fall) to the last reachable point — the player runs up to
    // the wall. Only a clamp that leaves nothing to walk answers
    // `ActionFailed`. An NPC (whose 500-unit grid search, for an
    // `Attackable`, ran on the worker) goes straight to the destination, off
    // the geodata.
    let points = match path {
        Some(p) if p.len() > 1 => p,
        _ => {
            if !is_player {
                crate::game_loop::npc::ai::movement::npc_no_path_move(world, object_id, to);
                return;
            }
            // A chase's search (`moveToPawn`) goes straight and announces
            // `MoveToPawn`.
            if crate::game_loop::combat::take_chase_path_reply(world, object_id, to, false) {
                return;
            }
            let (dx, dy) = ((to.0 - cur.x) as f64, (to.1 - cur.y) as f64);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance >= 3000.0 || (cur.z - to.2 > 300 && distance < 300.0) {
                helpers::send_action_failed(world, client_id);
                return;
            }
            let (vx, vy, vz) = world
                .geo_of(object_id)
                .get_valid_location(cur.x, cur.y, cur.z, to.0, to.1, to.2);
            let (wx, wy) = ((vx - cur.x) as f64, (vy - cur.y) as f64);
            if (wx * wx + wy * wy).sqrt() < 1.0 {
                helpers::send_action_failed(world, client_id);
                return;
            }
            start_move(world, client_id, object_id, cur, (vx, vy, vz), None);
            return;
        }
    };

    // A routed chase: `_clientMovingToPawnOffset = 0`.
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

/// The tail of `Creature.moveToLocation`: store the `MoveData` (heading,
/// speed-derived tick count, optional geodata route) and broadcast
/// `MoveToLocation` — including the mover, who does not self-predict and
/// only starts walking on the server's confirmation (Java `broadcastPacket`,
/// which `Player` overrides with `includeSelf == true`).
pub(crate) fn start_move(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    dest: (i32, i32, i32),
    geo_path: Option<GeoPath>,
) {
    let (target_x, target_y, target_z) = dest;
    let dx = (target_x - cur.x) as f64;
    let dy = (target_y - cur.y) as f64;
    let mut distance = (dx * dx + dy * dy).sqrt();
    // Java: when floating (flying / swimming) the Z leg is real travel, so it
    // counts toward the move duration (`distance = Math.hypot(distance, dz)`).
    // Same `_isFlying || isInWater` pair as the geodata gate — castle moats
    // included, so a moat crossing is timed as flat ground like Java does.
    let floating = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying)
        || is_in_water(world, object_id);
    if floating {
        let dz = (target_z - cur.z) as f64;
        distance = (distance * distance + dz * dz).sqrt();
    }
    let (start_x, start_y, start_z) = (cur.x, cur.y, cur.z);
    let heading = model::movement::calculate_heading(dx, dy);
    let Some(speed) = world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .map(components::stats::Speeds::move_speed)
    else {
        return;
    };
    // `ticksToMove = (int) (TICKS_PER_SECOND * distance / speed)`.
    let total_ticks = if speed > 0.0 {
        (10.0 * distance / speed) as u64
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
            // `broadcastMoveToLocation()` below.
            last_broadcast_tick: Some(start_tick),
        }),
    );
    crate::game_loop::combat::arm_arrived_revalidate(world, object_id, total_ticks);

    let move_pkt = server_packets::move_to_location(
        object_id,
        (target_x, target_y, target_z),
        (start_x, start_y, start_z),
    );
    // The mover's own copy (Java's `includeSelf` override on `Player`); an NPC
    // has no client, and `broadcast_to_others` covers the onlookers either way.
    if world.objects.has_component::<Player>(&object_id) {
        helpers::send_to_client(world, client_id, move_pkt.clone());
    }
    broadcast::broadcast_to_others(world, object_id, &move_pkt);
}

/// Port of `clientpackets/CannotMoveAnymore.runImpl` → the AI's
/// `EVT_ARRIVED_BLOCKED`: the client reports that the move it was walking is
/// blocked, at the location it actually reached.
///
/// Java's `CreatureAI.onActionArrivedBlocked` first drops a `MOVE_TO`/`CAST`
/// intention with `setIntention(ACTIVE)`, which for a player is
/// `setIntention(IDLE)`: its `clientStopMoving(null)` stops the walk at the
/// **server's** position (`stopMove(null)`, `StopMove` to everyone). The
/// following `clientStopMoving(location)` then finds nothing moving, so the
/// client's point is never applied. Only a walk under another intention (an
/// attack, interact or pick-up chase, a follow) reaches `stopMove(location)`:
/// the move (and any pending path request) is dropped, the player is placed
/// where the client says it stopped, and `StopMove` goes out to everyone
/// including the mover. A player standing still is neither moved nor
/// announced, so the packet cannot place a character anywhere it asks.
pub(crate) fn handle_cannot_move_anymore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some([x, y, z, heading]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    // `if (getIntention() == MOVE_TO || getIntention() == CAST) setIntention(ACTIVE)`
    // — an attack, interact, pick-up or follow intention survives, and its
    // own think re-issues the walk.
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
    // Not Java: the point is taken only if the player can have got there
    // (`reported`), and never while a slide is under way; otherwise the walk
    // ends at the server's position.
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
    // `stopMove(loc)`: `_move = null`, `_cursorKeyMovement = false`, and land
    // where the client says it stopped.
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

/// A player's `Intention.MOVE_TO`: the [`components::combat::MoveToIntent`]
/// that `setIntention(MOVE_TO)` set, while no later intention stands (an
/// attack, cast, interact, pick-up or follow carries its `Intent`, a cast in
/// flight its `Casting`). It outlives the walk until the arrival or another
/// intention ends it, as Java's does; a move no intention ordered is not it.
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

/// `CannotMoveAnymoreInVehicle` (0x76) — the deck-walking counterpart of
/// [`handle_cannot_move_anymore`]: the player stopped while standing on a
/// boat, so the position that changes is the **seat offset**, not a world
/// coordinate.
///
/// Java checks the boat id off the wire against the one the player is actually
/// on, which is what stops a forged packet re-seating someone onto a boat they
/// are not aboard.
pub(crate) fn handle_cannot_move_anymore_in_vehicle(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let mut r = commons::network::PacketReader::new(body);
    let Some([boat_id, x, y, z, heading]) = r.read_i32_array::<5>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `player.isInBoat() && player.getBoat().getObjectId() == _boatId`.
    use data::model::boat::InVehicle;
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
    // `setInVehiclePosition` — the seat on deck; the world position stays
    // the boat's.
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
