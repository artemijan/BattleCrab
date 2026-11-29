//! The boat engine: Java's `Boat`, `BoatManager.getNewBoat` and the parts
//! of the `vehicles/*` scripts a route needs. A ferry spawns and sails its
//! route, snapping to each waypoint and broadcasting `VehicleDeparture` (a
//! move order the client interpolates) and `VehicleInfo` (its position). At a
//! dock it anchors for a dwell: a staged schedule (`DockSchedule`) of
//! `CreatureSay` announcements ending in departure, while players board,
//! disembark and ride along. On departure the harbor collects its fare
//! (`payForRide`): a rider with the ticket has one taken, and a stowaway is
//! told so and put ashore. Riders walk on deck (`MoveToLocationInVehicle`)
//! and keep their seat as the boat sails. Under way it shouts its "arriving in
//! ~N minutes" lines (`DockSchedule.voyage`).
//!
//! The Essence dist has no `vehicles/*` scripts, so nothing calls
//! `getNewBoat` and no boat ever exists. The four Interlude ferries this
//! engine used to sail are gone; only tests register routes.
//!
//! SKIP(census): the busy-dock delay messages (`dockBusy`/`BUSY_*`) are not
//! ported. They need a second boat sharing a dock, and no route exists.

use crate::enums::ChatType;
use crate::game_loop::character::inventory::send_inventory_update;
use crate::game_loop::space::position::{maybe_position, set_position};
use crate::geo::distance::{dist3d_xyz, distance_2d_xy};
use crate::model::boat;

use crate::model::components::space::{Position, RegionCell};
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::{World, region_of};

use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::net::broadcast;
use crate::scheduler::ms_to_ticks;

/// Fallback dwell for a harbor with no announcement schedule.
const DWELL_MS: u64 = 60_000;

/// The `CreatureSay` sender id every ferry uses for its announcements (Java
/// passes `801` to every `new CreatureSay(ChatType.BOAT, 801, …)`).
const BOAT_CHAR_ID: i32 = 801;

/// `BoatManager.getNewBoat` plus the script's first `executePath`: spawn one
/// ferry docked at its last waypoint and set it sailing, returning the boat's
/// object id. `None` with `AllowBoat` off, as Java returns `null`.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Java's getNewBoat has no caller in the Essence dist"
    )
)]
pub(crate) fn spawn_boat(world: &mut World, route: boat::RouteId) -> Option<i32> {
    if !world.cfg.general.allow_boat {
        return None;
    }
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    // Start at the last waypoint. If it's a harbor, anchor there (leg points at
    // that dock so its dwell schedule resolves) and depart toward index 0;
    // otherwise the boat is mid-route and heads for index 0 at once.
    let waypoints = &world.boat_routes.get(route).waypoints;
    let last = waypoints.len() - 1;
    let start = waypoints[last];
    let leg = if start.dock { last } else { 0 };
    world.objects.spawn(
        oid,
        (
            boat::Boat {
                route,
                leg,
                heading: 0,
                moving: false,
            },
            Position {
                x: start.x,
                y: start.y,
                z: start.z,
                heading: 0,
            },
            RegionCell(region_of(start.x, start.y, start.z)),
        ),
    );
    let info = sp::vehicle_info(oid, start.x, start.y, start.z, 0);
    broadcast::broadcast_near_region(world, region_of(start.x, start.y, start.z), &info);
    // Anchored at a harbor → dwell (boardable); otherwise set sail at once.
    if start.dock {
        begin_dwell(world, oid);
    } else {
        move_to_next(world, oid);
    }
    Some(oid)
}

/// The waypoint the ferry is currently sailing toward (or anchored at).
fn target_of(world: &World, boat_oid: i32) -> Option<boat::VehiclePathPoint> {
    let b = world.objects.get_component::<boat::Boat>(&boat_oid)?;
    Some(b.target(world.boat_routes.get(b.route)))
}

/// Advance the ferry to the next waypoint of its cycle.
fn advance_boat(world: &mut World, boat_oid: i32) {
    if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
        b.advance(world.boat_routes.get(b.route));
    }
}

/// Begin the harbor dwell: run the announcement schedule if the anchored dock
/// has one, otherwise dwell silently for the default period.
fn begin_dwell(world: &mut World, boat_oid: i32) {
    let has_schedule = target_of(world, boat_oid).is_some_and(|wp| wp.schedule.is_some());
    if has_schedule {
        run_dwell_stage(world, boat_oid, 0);
    } else {
        schedule_depart(world, boat_oid);
    }
}

/// The next harbor the ferry sails to after the one it's anchored at — its
/// coordinates, so departure shouts also reach players waiting there (Java
/// `broadcastPacket(fromDock, toDock, ...)`). A single-harbor tour returns
/// its own dock.
fn next_dock(world: &World, boat_oid: i32) -> Option<(i32, i32, i32)> {
    let boat = world.objects.get_component::<boat::Boat>(&boat_oid)?;
    let waypoints = &world.boat_routes.get(boat.route).waypoints;
    let n = waypoints.len();
    (1..=n)
        .map(|i| waypoints[(boat.leg + i) % n])
        .find(|wp| wp.dock)
        .map(|wp| (wp.x, wp.y, wp.z))
}

/// One stage of a harbor's dwell schedule: broadcast its announcements (to this
/// harbor and the destination harbor), then schedule the next stage — or depart
/// after the last one. Driven by the `BoatDwellStage` scheduler task.
pub(crate) fn run_dwell_stage(world: &mut World, boat_oid: i32, stage_idx: usize) {
    let Some(boat) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    let route = world.boat_routes.get(boat.route);
    let dock = boat.target(route);
    let Some(sched) = route.schedule_of(&dock) else {
        return;
    };
    let Some(stage) = sched.stages.get(stage_idx) else {
        return;
    };

    let here = region_of(dock.x, dock.y, dock.z);
    let there = next_dock(world, boat_oid).map(|(x, y, z)| region_of(x, y, z));
    for &mid in &stage.messages {
        let say = sp::creature_say_system(ChatType::Boat, sched.char_id, mid as i32);
        broadcast::broadcast_near_region(world, here, &say);
        if let Some(there) = there
            && there != here
        {
            broadcast::broadcast_near_region(world, there, &say);
        }
    }
    let then_ms = stage.then_ms;
    let is_last = stage_idx + 1 >= sched.stages.len();

    if !is_last {
        let fire_at = world.tick + ms_to_ticks(then_ms);
        world.scheduler.schedule(
            fire_at,
            ScheduledTask::BoatDwellStage {
                boat_object_id: boat_oid,
                stage: stage_idx + 1,
            },
        );
    } else {
        depart(world, boat_oid);
    }
}

fn schedule_depart(world: &mut World, boat_oid: i32) {
    let fire_at = world.tick + ms_to_ticks(DWELL_MS);
    world.scheduler.schedule(
        fire_at,
        ScheduledTask::BoatDepart {
            boat_object_id: boat_oid,
        },
    );
}

/// Weigh anchor: collect the fare from everyone aboard, then advance to the
/// next leg of the cycle and set sail. The fare is charged while still docked
/// (before `move_to_next` sets `moving`), matching Java's `payForRide` in the
/// same `case` that departs. Driven by the last dwell stage, or by the
/// `BoatDepart` task when the harbor has no announcements to make.
pub(crate) fn depart(world: &mut World, boat_oid: i32) {
    // Capture the departing dock's fare and voyage shout delays (by schedule
    // index, for the scheduler tasks) before advancing off it.
    let dock_info: Option<(u16, boat::Fare, Vec<u64>)> = world
        .objects
        .get_component::<boat::Boat>(&boat_oid)
        .and_then(|b| {
            let route = world.boat_routes.get(b.route);
            b.target(route).schedule.map(|si| {
                let s = &route.schedules[si as usize];
                (
                    si,
                    s.fare,
                    s.voyage.iter().map(|&(delay, _)| delay).collect(),
                )
            })
        });
    if let Some((_, fare, _)) = &dock_info {
        pay_for_ride(world, boat_oid, *fare);
    }
    advance_boat(world, boat_oid);
    move_to_next(world, boat_oid);
    // Schedule the in-transit "arriving in ~N minutes" shouts for this leg.
    if let Some((schedule, _, delays)) = dock_info {
        for (shout, delay_ms) in delays.into_iter().enumerate() {
            let fire_at = world.tick + ms_to_ticks(delay_ms);
            world.scheduler.schedule(
                fire_at,
                ScheduledTask::BoatVoyageShout {
                    boat_object_id: boat_oid,
                    schedule,
                    shout: shout as u16,
                },
            );
        }
    }
}

/// The `BoatVoyageShout` task: an in-transit arrival announcement, resolved by
/// schedule/shout index into the boat's route. Skipped if the ferry has already
/// docked (a late shout from the previous leg).
pub(crate) fn handle_voyage_shout(world: &mut World, boat_oid: i32, schedule: u16, shout: u16) {
    let Some(boat) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    if !boat.moving {
        return;
    }
    let route = world.boat_routes.get(boat.route);
    let Some(sched) = route.schedules.get(schedule as usize) else {
        return;
    };
    let Some((_, messages)) = sched.voyage.get(shout as usize) else {
        return;
    };
    for &mid in messages {
        let say = sp::creature_say_system(ChatType::Boat, BOAT_CHAR_ID, mid as i32);
        broadcast_to_route_docks(world, boat_oid, &say);
    }
}

/// Broadcast to the region around every harbor on the ferry's route (Java sends
/// arrival announcements to both the source and destination docks).
fn broadcast_to_route_docks(world: &World, boat_oid: i32, packet: &[u8]) {
    let Some(boat) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    let mut regions: Vec<crate::world::Region> = Vec::new();
    let waypoints = &world.boat_routes.get(boat.route).waypoints;
    for wp in waypoints.iter().filter(|w| w.dock) {
        let r = region_of(wp.x, wp.y, wp.z);
        if !regions.contains(&r) {
            regions.push(r);
        }
    }
    for r in regions {
        broadcast::broadcast_near_region(world, r, packet);
    }
}

/// `Vehicle.payForRide`: charge each rider the boat ticket as the ferry leaves.
/// A rider who holds the ticket has one consumed (free for Innadril, ticket id
/// 0); one who does not is told so and put ashore at the harbor.
fn pay_for_ride(world: &mut World, boat_oid: i32, fare: boat::Fare) {
    // The ticket item id 0 means free passage — nobody is charged or ousted.
    if fare.ticket_item_id == 0 {
        return;
    }
    let riders: Vec<i32> = collect_riders(world, boat_oid);
    for player in riders {
        let changes = world
            .objects
            .get_component_mut::<crate::model::inventory::Inventory>(&player)
            .map(|inv| inv.remove_item(fare.ticket_item_id, 1))
            .unwrap_or_default();
        if changes.is_empty() {
            // No ticket: Java sends the message and teleports them off.
            send_sm_bare_to_player(
                world,
                player,
                sp::sm_ids::YOU_DO_NOT_POSSESS_THE_CORRECT_TICKET,
            );
            oust_rider(world, player, boat_oid, fare);
        } else {
            send_inventory_update(world, player, changes);
        }
    }
}

/// Every player currently riding `boat_oid`.
fn collect_riders(world: &mut World, boat_oid: i32) -> Vec<i32> {
    let mut riders = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &boat::InVehicle)>(|(p, v)| {
            if v.boat_object_id == boat_oid {
                riders.push(p.object_id);
            }
        });
    riders
}

/// Put a ticketless rider ashore: drop them from the boat and teleport them to
/// the harbor `oust` location.
fn oust_rider(world: &mut World, player: i32, boat_oid: i32, fare: boat::Fare) {
    world.objects.remove_component::<boat::InVehicle>(&player);
    let off = sp::get_off_vehicle(player, boat_oid, fare.oust_x, fare.oust_y, fare.oust_z);
    broadcast::broadcast_including_self(world, player, &off);
    crate::game_loop::death::teleport_player(world, player, fare.oust_x, fare.oust_y, fare.oust_z);
}

/// `Boat.moveToNextRoutePoint`: head for the current waypoint — face it,
/// broadcast the move order, and schedule arrival by travel time.
fn move_to_next(world: &mut World, boat_oid: i32) {
    let Some((target, cur)) = target_of(world, boat_oid).zip(maybe_position(world, boat_oid))
    else {
        return;
    };
    let heading = heading_toward(cur.x, cur.y, target.x, target.y);
    if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
        b.heading = heading;
        b.moving = true;
    }
    if let Some(p) = world.objects.get_component_mut::<Position>(&boat_oid) {
        p.heading = heading;
    }

    let departure = sp::vehicle_departure(
        boat_oid,
        target.move_speed,
        target.rotation_speed,
        target.x,
        target.y,
        target.z,
    );
    broadcast::broadcast_near_region(world, region_of(cur.x, cur.y, cur.z), &departure);

    // Travel time: distance / speed (units per second → ms).
    let dist = distance_2d_xy(target.x, target.y, cur.x, cur.y);
    let travel_ms = (dist / target.move_speed.max(1) as f64 * 1000.0).max(100.0) as u64;
    let fire_at = world.tick + ms_to_ticks(travel_ms);
    world.scheduler.schedule(
        fire_at,
        ScheduledTask::BoatArrive {
            boat_object_id: boat_oid,
        },
    );
}

/// The `BoatArrive` task: snap to the waypoint, broadcast the position, then set
/// sail for the next one.
pub(crate) fn handle_arrive(world: &mut World, boat_oid: i32) {
    let Some(target) = target_of(world, boat_oid) else {
        return;
    };
    let heading = world
        .objects
        .get_component::<boat::Boat>(&boat_oid)
        .map(|b| b.heading)
        .unwrap_or(0);
    set_position(world, boat_oid, (target.x, target.y, target.z));
    if let Some(cell) = world.objects.get_component_mut::<RegionCell>(&boat_oid) {
        cell.0 = region_of(target.x, target.y, target.z);
    }
    let info = sp::vehicle_info(boat_oid, target.x, target.y, target.z, heading);
    broadcast::broadcast_near_region(world, region_of(target.x, target.y, target.z), &info);

    // Passengers rode along — snap them to the boat's new position (+ their seat).
    move_passengers(world, boat_oid, target.x, target.y, target.z);

    // At a harbor: anchor (leg stays on the dock so its dwell schedule resolves)
    // and begin the dwell. Elsewhere: advance the cycle and sail on.
    if target.dock {
        if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
            b.moving = false;
        }
        begin_dwell(world, boat_oid);
    } else {
        advance_boat(world, boat_oid);
        move_to_next(world, boat_oid);
    }
}

/// Snap every player riding this boat to `(bx,by,bz)` plus their seat offset.
fn move_passengers(world: &mut World, boat_oid: i32, bx: i32, by: i32, bz: i32) {
    let mut riders: Vec<(i32, (i32, i32, i32))> = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &boat::InVehicle)>(|(p, v)| {
            if v.boat_object_id == boat_oid {
                riders.push((p.object_id, (v.seat_x, v.seat_y, v.seat_z)));
            }
        });
    for (player_oid, (sx, sy, sz)) in riders {
        set_position(world, player_oid, (bx + sx, by + sy, bz + sz));
    }
}

/// `RequestGetOnVehicle`: board a ferry. Java gates it on the boat existing,
/// being **anchored** (not moving), and the player being within 1000 units;
/// `seat` is the seat position relative to the boat.
pub(crate) fn board(world: &mut World, player: i32, boat_oid: i32, seat: (i32, i32, i32)) {
    // Not already aboard.
    if world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .is_some()
    {
        return;
    }
    let Some((bx, by, bz, moving)) = boat_state(world, boat_oid) else {
        return;
    };
    if moving {
        return;
    }
    let Some(pp) = maybe_position(world, player) else {
        return;
    };
    if dist3d_xyz(pp.x, pp.y, pp.z, bx, by, bz) > 1000.0 {
        return;
    }
    world.objects.add_components(
        &player,
        boat::InVehicle {
            boat_object_id: boat_oid,
            seat_x: seat.0,
            seat_y: seat.1,
            seat_z: seat.2,
        },
    );
    set_position(world, player, (bx + seat.0, by + seat.1, bz + seat.2));
    let pkt = sp::get_on_vehicle(player, boat_oid, seat.0, seat.1, seat.2);
    broadcast::broadcast_including_self(world, player, &pkt);
}

/// `RequestGetOffVehicle`: step off onto the dock at `(x,y,z)`. Only while the
/// boat this player rides is anchored.
pub(crate) fn disembark(world: &mut World, player: i32, boat_oid: i32, exit: (i32, i32, i32)) {
    let Some(iv) = world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .copied()
    else {
        return;
    };
    if iv.boat_object_id != boat_oid {
        return;
    }
    if boat_state(world, boat_oid).is_none_or(|(_, _, _, moving)| moving) {
        return;
    }
    world.objects.remove_component::<boat::InVehicle>(&player);
    set_position(world, player, (exit.0, exit.1, exit.2));
    let pkt = sp::get_off_vehicle(player, boat_oid, exit.0, exit.1, exit.2);
    broadcast::broadcast_including_self(world, player, &pkt);
}

/// `RequestMoveToLocationInVehicle` → `Player.setInVehiclePosition` +
/// `MoveToLocationInVehicle`: the player walks around on the boat's deck.
/// `dest`/`origin` are positions relative to the boat. A no-op move (dest ==
/// origin) just stops them; otherwise their seat is updated to `dest` so they
/// ride at the new spot, and the walk is broadcast for everyone to see.
pub(crate) fn move_in_vehicle(
    world: &mut World,
    player: i32,
    boat_oid: i32,
    dest: (i32, i32, i32),
    origin: (i32, i32, i32),
) {
    // Must actually be aboard this boat (Java resolves/repairs the vehicle ref;
    // we require the rider to already hold the matching InVehicle).
    let Some(iv) = world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .copied()
    else {
        return;
    };
    if iv.boat_object_id != boat_oid || boat_state(world, boat_oid).is_none() {
        return;
    }

    // A zero-length move is the client asking to stop where it is.
    if dest == origin {
        let heading = world
            .objects
            .get_component::<Position>(&player)
            .map(|p| p.heading)
            .unwrap_or(0);
        let stop = sp::stop_move_in_vehicle(player, boat_oid, dest.0, dest.1, dest.2, heading);
        crate::game_loop::helpers::send_to_player(world, player, stop);
        return;
    }

    // Update the rider's seat so `move_passengers` keeps them at the new spot,
    // and snap their absolute position to it now.
    if let Some(v) = world.objects.get_component_mut::<boat::InVehicle>(&player) {
        v.seat_x = dest.0;
        v.seat_y = dest.1;
        v.seat_z = dest.2;
    }
    if let Some((bx, by, bz, _)) = boat_state(world, boat_oid)
        && let Some(p) = world.objects.get_component_mut::<Position>(&player)
    {
        p.x = bx + dest.0;
        p.y = by + dest.1;
        p.z = bz + dest.2;
    }
    let mov = sp::move_to_location_in_vehicle(player, boat_oid, dest, origin);
    broadcast::broadcast_including_self(world, player, &mov);
}

/// `isInBoat`: the player's vehicle is a boat, not a shuttle.
pub(crate) fn is_in_boat(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .is_some_and(|v| world.objects.has_component::<boat::Boat>(&v.boat_object_id))
}

/// A boat's `(x, y, z, moving)`, if the object is a boat.
fn boat_state(world: &World, boat_oid: i32) -> Option<(i32, i32, i32, bool)> {
    let moving = world.objects.get_component::<boat::Boat>(&boat_oid)?.moving;
    let p = world.objects.get_component::<Position>(&boat_oid)?;
    Some((p.x, p.y, p.z, moving))
}

/// L2 heading (`0..65536`) from `(x1,y1)` toward `(x2,y2)`.
fn heading_toward(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    let angle = ((y2 - y1) as f64).atan2((x2 - x1) as f64); // -π..π
    let units = angle / std::f64::consts::TAU * 65536.0;
    (units as i32).rem_euclid(65536)
}

// The packet readers, moved out of dispatch.rs to live with the flows they feed.
/// `RequestGetOnVehicle` / `RequestGetOffVehicle`: read `boatId + (x, y, z)` and
/// board / disembark for the in-game player (G24.5).
pub(crate) fn handle_get_on_off_vehicle(
    world: &mut World,
    client_id: u32,
    body: &[u8],
    boarding: bool,
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([boat_oid, x, y, z]) = r.read_i32_array::<4>() else {
        return;
    };
    if boarding {
        board(world, player, boat_oid, (x, y, z));
    } else {
        disembark(world, player, boat_oid, (x, y, z));
    }
}

/// `RequestMoveToLocationInVehicle`: the player walks around on a ferry's deck.
/// Reads boatId + target (x,y,z) + origin (x,y,z), all relative to the boat.
pub(crate) fn handle_move_in_vehicle(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(boat_oid), Some(tx), Some(ty), Some(tz), Some(ox), Some(oy), Some(oz)) = (
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
    ) else {
        return;
    };
    // `RequestMoveToLocationInVehicle` opens with the same NPC-talk block as
    // `MoveToLocation`.
    if crate::game_loop::space::position::talk_blocks_move(world, client_id, player) {
        return;
    }
    move_in_vehicle(world, player, boat_oid, (tx, ty, tz), (ox, oy, oz));
}

/// `MoveToLocationInAirShip` (0xD0:0x20): a walk on an airship's deck. No
/// airship exists in this dist (see the module doc), so every request ends
/// before the walk.
/// - A target equal to the origin answers `StopMoveInVehicle` from the
///   player's in-vehicle position. That position is null for anyone who has
///   never been aboard, which is everyone, so the packet throws as it is
///   written and nothing arrives.
/// - Every other request ends in `ActionFailed`: the bow, sitting and
///   movement checks and the "not on an airship" check all send it.
pub(crate) fn handle_move_in_airship(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let mut v = [0i32; 7];
    for x in &mut v {
        let Some(read) = r.read_i32() else {
            return;
        };
        *x = read;
    }
    if world.player_oid(client_id).is_none() {
        return;
    }
    if v[1..4] == v[4..7] {
        return;
    }
    crate::game_loop::helpers::send_action_failed(world, client_id);
}

/// `MoveToLocationAirShip` (0xD0:0x35): a captain's steering command. With no
/// airship, `isInAirShip()` is always false and the request returns.
pub(crate) fn handle_move_airship(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    if r.read_i32().is_none() || r.read_i32().is_none() {
        return;
    }
    let _ = world.player_oid(client_id);
}
