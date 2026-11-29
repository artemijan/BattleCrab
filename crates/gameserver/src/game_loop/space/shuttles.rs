//! The shuttles: Java's `ShuttleData` spawn, `Shuttle`, the `Vehicle` path
//! walk it uses, `ShuttleEngine` and the four `clientpackets/shuttle`
//! requests. The data has three: two Magmeld elevators and the Cruma one.
//!
//! The engine's six-step cycle, after a first run 1 s past the spawn:
//! - 0: world door 1 opens and door 2 closes, stop 0 opens and stop 1
//!   closes, then `ExShuttleInfo`. Next run in 15 s.
//! - 1: both doors and both stops close, then `ExShuttleInfo`. Next run in
//!   1 s.
//! - 2: route 0 starts. The path's end runs the engine 10 ms later.
//! - 3 to 5: the same for door 2, stop 1 and route 1.
//!
//! A path walks its route points (`executePath` / `moveToNextRoutePoint`).
//! Each point sets move speed 350 and rotation speed 4000, the
//! `VehiclePathPoint(Location)` defaults. A vehicle flies, so a leg takes
//! its 3D distance over the speed, and a purely vertical one keeps its
//! heading. Each data route is a single vertical point.
//!
//! As Java writes them:
//! - Only the first point of a path broadcasts `ExShuttleMove`, through
//!   `ShuttleAI.moveTo`. Later points start moving without a packet.
//! - `RequestShuttleGetOn` picks the first visible shuttle within 3D range
//!   1000. It ignores whether boarding failed, then sets the in-vehicle
//!   position to the client's x, y, z for anyone in a vehicle, this or
//!   another. The `ExShuttleGetOn` that boarding broadcast shares that
//!   position object and is written later, so it carries the client's
//!   seat, not the (0, 0, 0) set before it.
//! - `MoveToLocationInShuttle` with the target at the origin answers
//!   `ExStopMoveInShuttle` with the packet's boat id. Off a vehicle the
//!   packet throws on the missing in-vehicle position, so nothing is sent.
//!   Any other walk sets the seat on any vehicle, and only a shuttle's rider
//!   gets the broadcast (the packet throws for anyone else).
//! - `RequestShuttleGetOff` does not check the shuttle's state.
//!
//! Narrowings:
//! - Java's walk sets the in-vehicle position even on a player who is on
//!   no vehicle, where it lingers for a later stop answer. Here only a rider
//!   has a seat.
//! - Java moves riders with the shuttle on every movement update. Here they
//!   move to it when a leg ends, and the shuttle's own position is
//!   interpolated along the leg (`Shuttle::current_xyz`).
//! - The stuck-shuttle monitor (`_monitorTask`) and the arrival revalidate
//!   are not ported.

use commons::network::PacketReader;

use crate::data::item_data::kinds::WeaponType;
use crate::data::shuttle_data::{self, ShuttleDef};
use crate::game_loop::character::sit_stand;
use crate::game_loop::combat::ranged::equipped_weapon_type;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::doors;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::position::{maybe_position, set_position};
use crate::geo::distance::{dist3d_xyz, distance_2d_xy};
use crate::model::boat::InVehicle;
use crate::model::components::combat::AttackState;
use crate::model::components::space::{Position, RegionCell};
use crate::model::movement::calculate_heading;
use crate::model::shuttle::{Shuttle, ShuttleLeg, ShuttleStopState};
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::session::ClientSession;
use crate::world::{Region, World, region_of, regions_adjacent};

/// `ShuttleEngine.DELAY`.
const DOOR_OPEN_MS: u64 = 15_000;
/// `VehiclePathPoint(Location)`'s speeds.
const POINT_MOVE_SPEED: i32 = 350;
const POINT_ROTATION_SPEED: i32 = 4000;

/// `ShuttleData.load`: spawn every shuttle of `data/ShuttleData.xml`.
pub(crate) fn spawn_at_boot(world: &mut World) {
    for def in shuttle_data::load_from(&world.data.root) {
        spawn_shuttle(world, &def);
    }
    tracing::info!("ShuttleData: Loaded {} shuttles.", world.shuttles.len());
}

/// `ShuttleData.init`'s per-shuttle spawn: at the data location, speed 300
/// and rotation 0, its engine first running a second later.
fn spawn_shuttle(world: &mut World, def: &ShuttleDef) {
    let object_id = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    let now = world.now_millis();
    let door = |i: usize| def.doors.get(i).copied().unwrap_or(0);
    world.objects.spawn(
        object_id,
        (
            Shuttle {
                id: def.id,
                doors: [door(0), door(1)],
                stops: def
                    .stops
                    .iter()
                    .map(|s| ShuttleStopState {
                        id: s.id,
                        dimensions: s.dimensions.clone(),
                        open: true,
                        changed_at_ms: now,
                    })
                    .collect(),
                routes: def.routes.clone(),
                cycle: 0,
                move_speed: 300,
                rotation_speed: 0,
                path: None,
                run_state: 0,
                leg: None,
            },
            Position {
                x: def.x,
                y: def.y,
                z: def.z,
                heading: def.heading,
            },
            RegionCell(region_of(def.x, def.y, def.z)),
        ),
    );
    world.shuttles.push(object_id);
    broadcast_info(world, object_id);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(1000),
        ScheduledTask::ShuttleEngine { object_id },
    );
}

/// `Vehicle.deleteMe`: the riders are let go without a packet
/// (`oustPlayer`), the shuttle leaves the world and the list.
pub(crate) fn delete_me(world: &mut World, object_id: i32) {
    for rider in riders(world, object_id) {
        world.objects.remove_component::<InVehicle>(&rider);
    }
    if let Some(cell) = world.objects.get_component::<RegionCell>(&object_id) {
        broadcast::broadcast_near_region(world, cell.0, &sp::delete_object(object_id));
    }
    world.objects.despawn(&object_id);
    world.shuttles.retain(|&id| id != object_id);
}

/// `ShuttleData.reload`: every shuttle goes and the data's spawn again.
pub(crate) fn reload(world: &mut World) {
    for id in world.shuttles.clone() {
        delete_me(world, id);
    }
    spawn_at_boot(world);
}

/// The shuttle a player rides (`getShuttle`), if their vehicle is one.
pub(crate) fn shuttle_of(world: &World, player: i32) -> Option<i32> {
    let iv = world.objects.get_component::<InVehicle>(&player)?;
    world
        .objects
        .has_component::<Shuttle>(&iv.boat_object_id)
        .then_some(iv.boat_object_id)
}

fn riders(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &InVehicle)>(|(p, v)| {
            if v.boat_object_id == object_id {
                out.push(p.object_id);
            }
        });
    out
}

/// The shuttle's `getX/Y/Z` now.
fn current_xyz(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    let s = world.objects.get_component::<Shuttle>(&object_id)?;
    let p = world.objects.get_component::<Position>(&object_id)?;
    Some(s.current_xyz((p.x, p.y, p.z), world.now_millis()))
}

/// The shuttles a region's neighbourhood sees.
pub(crate) fn visible_from(world: &World, region: Region) -> Vec<i32> {
    world
        .shuttles
        .iter()
        .copied()
        .filter(|id| {
            world
                .objects
                .get_component::<RegionCell>(id)
                .is_some_and(|c| regions_adjacent(region, c.0))
        })
        .collect()
}

fn info_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    let s = world.objects.get_component::<Shuttle>(&object_id)?;
    let heading = world.objects.get_component::<Position>(&object_id)?.heading;
    let (x, y, z) = current_xyz(world, object_id)?;
    let now = world.now_millis();
    let stops: Vec<_> = s
        .stops
        .iter()
        .map(|st| {
            (
                st.id,
                st.dimensions.as_slice(),
                st.open,
                st.has_changed(now),
            )
        })
        .collect();
    Some(sp::ex_shuttle_info(
        object_id,
        (x, y, z, heading),
        s.id,
        &stops,
    ))
}

/// `Shuttle.sendInfo`.
pub(crate) fn send_info(world: &World, session: &ClientSession, object_id: i32) {
    if let Some(pkt) = info_packet(world, object_id) {
        session.send(pkt);
    }
}

/// `broadcastShuttleInfo`.
fn broadcast_info(world: &World, object_id: i32) {
    let Some(cell) = world.objects.get_component::<RegionCell>(&object_id) else {
        return;
    };
    if let Some(pkt) = info_packet(world, object_id) {
        broadcast::broadcast_near_region(world, cell.0, &pkt);
    }
}

fn set_stop(world: &mut World, object_id: i32, stop_id: i32, open: bool) {
    let now = world.now_millis();
    if let Some(stop) = world
        .objects
        .get_component_mut::<Shuttle>(&object_id)
        .and_then(|s| s.stops.iter_mut().find(|st| st.id == stop_id))
    {
        stop.set_open(open, now);
    }
}

fn schedule_engine(world: &mut World, object_id: i32, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        ScheduledTask::ShuttleEngine { object_id },
    );
}

/// The `ShuttleEngine` task (`ShuttleEngine.run`).
pub(crate) fn run_engine(world: &mut World, object_id: i32) {
    let Some((cycle, [door1, door2])) = world
        .objects
        .get_component::<Shuttle>(&object_id)
        .map(|s| (s.cycle, s.doors))
    else {
        return;
    };
    match cycle {
        0 | 3 => {
            let (open, closed) = if cycle == 0 {
                (door1, door2)
            } else {
                (door2, door1)
            };
            if cycle == 0 {
                doors::open_door_by_id(world, open);
                doors::close_door_by_id(world, closed);
            } else {
                doors::close_door_by_id(world, closed);
                doors::open_door_by_id(world, open);
            }
            let (open_stop, closed_stop) = if cycle == 0 { (0, 1) } else { (1, 0) };
            set_stop(world, object_id, open_stop, true);
            set_stop(world, object_id, closed_stop, false);
            broadcast_info(world, object_id);
            schedule_engine(world, object_id, DOOR_OPEN_MS);
        }
        1 | 4 => {
            doors::close_door_by_id(world, door1);
            doors::close_door_by_id(world, door2);
            set_stop(world, object_id, 0, false);
            set_stop(world, object_id, 1, false);
            broadcast_info(world, object_id);
            schedule_engine(world, object_id, 1000);
        }
        _ => execute_path(world, object_id, if cycle == 2 { 0 } else { 1 }),
    }
    // `_cycle++`, after `executePath` has run (and maybe ended) the path.
    if let Some(s) = world.objects.get_component_mut::<Shuttle>(&object_id) {
        s.cycle = if s.cycle >= 5 { 0 } else { s.cycle + 1 };
    }
}

/// `Vehicle.executePath`: the route's first point sets the speeds and moves
/// through `ShuttleAI.moveTo`, which broadcasts `ExShuttleMove`. A route
/// that is missing throws in Java and ends the run; an empty one idles.
fn execute_path(world: &mut World, object_id: i32, route: usize) {
    let Some(first) = world
        .objects
        .get_component_mut::<Shuttle>(&object_id)
        .and_then(|s| {
            let first = s.routes.get(route)?.first().copied();
            s.path = Some(route);
            s.run_state = 0;
            if first.is_some() {
                s.move_speed = POINT_MOVE_SPEED;
                s.rotation_speed = POINT_ROTATION_SPEED;
            }
            first
        })
    else {
        return;
    };
    move_to_location(world, object_id, first);
    let Some(s) = world.objects.get_component::<Shuttle>(&object_id) else {
        return;
    };
    let pkt = sp::ex_shuttle_move(object_id, s.move_speed, s.rotation_speed, first);
    if let Some(cell) = world.objects.get_component::<RegionCell>(&object_id) {
        broadcast::broadcast_near_region(world, cell.0, &pkt);
    }
}

/// `Creature.moveToLocation` for a flying vehicle: no distance arrives at
/// once, any other leg arrives after its 3D distance over the speed.
fn move_to_location(world: &mut World, object_id: i32, to: (i32, i32, i32)) {
    let Some(from) = current_xyz(world, object_id) else {
        return;
    };
    let dist = dist3d_xyz(from.0, from.1, from.2, to.0, to.1, to.2);
    if dist < 1.0 {
        move_to_next_route_point(world, object_id);
        return;
    }
    if distance_2d_xy(from.0, from.1, to.0, to.1) > 1.0
        && let Some(p) = world.objects.get_component_mut::<Position>(&object_id)
    {
        p.heading = calculate_heading(f64::from(to.0 - from.0), f64::from(to.1 - from.1));
    }
    let now = world.now_millis();
    let Some(s) = world.objects.get_component_mut::<Shuttle>(&object_id) else {
        return;
    };
    let travel_ms = (dist * 1000.0 / f64::from(s.move_speed.max(1))) as u64;
    s.leg = Some(ShuttleLeg {
        from,
        to,
        start_ms: now,
        end_ms: now + travel_ms as i64,
    });
    world.scheduler.schedule(
        world.tick + ms_to_ticks(travel_ms).max(1),
        ScheduledTask::ShuttleArrive { object_id },
    );
}

/// The `ShuttleArrive` task: the leg ends at its point, the riders are
/// moved to it, and the path goes on.
pub(crate) fn handle_arrive(world: &mut World, object_id: i32) {
    let Some(leg) = world
        .objects
        .get_component_mut::<Shuttle>(&object_id)
        .and_then(|s| s.leg.take())
    else {
        return;
    };
    set_position(world, object_id, leg.to);
    if let Some(cell) = world.objects.get_component_mut::<RegionCell>(&object_id) {
        cell.0 = region_of(leg.to.0, leg.to.1, leg.to.2);
    }
    for rider in riders(world, object_id) {
        set_position(world, rider, leg.to);
    }
    move_to_next_route_point(world, object_id);
}

/// `Vehicle.moveToNextRoutePoint`: the next point moves on without a
/// packet; past the last, the path ends and the engine runs in 10 ms.
fn move_to_next_route_point(world: &mut World, object_id: i32) {
    let Some(next) = world
        .objects
        .get_component_mut::<Shuttle>(&object_id)
        .map(|s| {
            let point = s.path.and_then(|route| {
                s.run_state += 1;
                let point = s.routes.get(route)?.get(s.run_state).copied();
                if point.is_none() {
                    s.path = None;
                }
                point
            });
            if point.is_some() {
                s.move_speed = POINT_MOVE_SPEED;
                s.rotation_speed = POINT_ROTATION_SPEED;
            }
            point
        })
    else {
        return;
    };
    match next {
        Some(point) => move_to_location(world, object_id, point),
        None => schedule_engine(world, object_id, 10),
    }
}

/// `RequestShuttleGetOn` (0xD0:0x7F): the character id, then the seat.
pub(crate) fn handle_get_on(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some([_char_id, x, y, z]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let (Some(pos), Some(cell)) = (
        maybe_position(world, player),
        world
            .objects
            .get_component::<RegionCell>(&player)
            .map(|c| c.0),
    ) else {
        return;
    };
    let instance = helpers::instance_of(world, player);
    let found = visible_from(world, cell).into_iter().find_map(|id| {
        let at = current_xyz(world, id)?;
        (helpers::instance_of(world, id) == instance
            && dist3d_xyz(at.0, at.1, at.2, pos.x, pos.y, pos.z) < 1000.0)
            .then_some((id, at))
    });
    let Some((shuttle, at)) = found else {
        return;
    };
    // `Shuttle.addPassenger`: no one already on a vehicle.
    if !world.objects.has_component::<InVehicle>(&player) {
        world.objects.add_components(
            &player,
            InVehicle {
                boat_object_id: shuttle,
                seat_x: 0,
                seat_y: 0,
                seat_z: 0,
            },
        );
        broadcast::broadcast_including_self(
            world,
            player,
            &sp::ex_shuttle_get_on(player, shuttle, (x, y, z)),
        );
        set_position(world, player, at);
    }
    if let Some(iv) = world.objects.get_component_mut::<InVehicle>(&player) {
        (iv.seat_x, iv.seat_y, iv.seat_z) = (x, y, z);
    }
}

/// `RequestShuttleGetOff` (0xD0:0x80): the character id, then where the
/// rider steps off (`Shuttle.removePassenger`).
pub(crate) fn handle_get_off(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some([_char_id, x, y, z]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(shuttle) = shuttle_of(world, player) else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&player);
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_shuttle_get_off(player, shuttle, (x, y, z)),
    );
    set_position(world, player, (x, y, z));
}

/// `MoveToLocationInShuttle` (0xD0:0x81): the boat id, the target and the
/// origin, both relative to the shuttle.
pub(crate) fn handle_move_in_shuttle(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some([boat_id, tx, ty, tz, ox, oy, oz]) = r.read_i32_array::<7>() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if (tx, ty, tz) == (ox, oy, oz) {
        let seat = world
            .objects
            .get_component::<InVehicle>(&player)
            .map(|iv| (iv.seat_x, iv.seat_y, iv.seat_z));
        if let Some(seat) = seat {
            let heading = maybe_position(world, player).map_or(0, |p| p.heading);
            helpers::send_to_client(
                world,
                client_id,
                sp::ex_stop_move_in_shuttle(player, boat_id, seat, heading),
            );
        }
        return;
    }
    let attacking = world
        .objects
        .get_component::<AttackState>(&player)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if attacking && equipped_weapon_type(world, player) == Some(WeaponType::Bow) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if sit_stand::is_sitting(world, player) || abnormal::is_movement_disabled(world, player) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if let Some(iv) = world.objects.get_component_mut::<InVehicle>(&player) {
        (iv.seat_x, iv.seat_y, iv.seat_z) = (tx, ty, tz);
    }
    if let Some(shuttle) = shuttle_of(world, player) {
        broadcast::broadcast_including_self(
            world,
            player,
            &sp::ex_move_to_location_in_shuttle(player, shuttle, (tx, ty, tz), (ox, oy, oz)),
        );
    }
}

/// `CannotMoveAnymoreInShuttle` (0xD0:0x82): the boat id, the seat and the
/// heading, for a rider of that shuttle.
pub(crate) fn handle_cannot_move_anymore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some([boat_id, x, y, z, heading]) = r.read_i32_array::<5>() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if shuttle_of(world, player) != Some(boat_id) {
        return;
    }
    if let Some(iv) = world.objects.get_component_mut::<InVehicle>(&player) {
        (iv.seat_x, iv.seat_y, iv.seat_z) = (x, y, z);
    }
    if let Some(p) = world.objects.get_component_mut::<Position>(&player) {
        p.heading = heading;
    }
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_stop_move_in_shuttle(player, boat_id, (x, y, z), heading),
    );
}
