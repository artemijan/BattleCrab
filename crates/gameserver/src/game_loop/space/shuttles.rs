//! Shuttles — the port of `Shuttle`, `ShuttleAI`, `ShuttleEngine` and the
//! `Vehicle` half they use: the two lifts of Magmeld and the one between the
//! entrance of Cruma Tower and its depths.
//!
//! A lift stands at a landing for 15 s with that landing's door open, shuts
//! it, leaves a second later for the other landing, opens that one's door,
//! and so on for ever. The client says when a player walks on or off, and
//! walks them about inside; riders carry the same [`InVehicle`] as those of
//! ferries and airships and are where the lift is. Java does not count a lift
//! among what forbids bookmarks, couple actions or enchanting.
//!
//! Java bugs fixed here (docs/PLAN_SALVATION.md):
//! - **F266** The way off is any point the client names, however far: a free
//!   teleport to anywhere. It must be as near as the way on (1000). Who
//!   teleports away from a lift stays in its list of passengers, and can never
//!   get on it again. Who logs out in a lift comes back in the middle of the
//!   shaft and falls; they wake outside the door of the landing it was going
//!   to. Everyone is told that a newcomer stands in the middle, for the packet
//!   goes out before the place is noted. A lift that comes into view on its
//!   way stands still until it arrives. A step inside a lift by someone not in
//!   one is an exception in the log.

use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::doors;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::distance::dist3d_xyz;
use crate::game_loop::space::position::{maybe_position, set_position};
use crate::game_loop::space::{airships, visibility, zones};
use crate::game_loop::world::World;
use bevy_ecs::component::Component;
use data::model::boat::InVehicle;
use data::model::components::space::{Movement, Position, RegionCell};
use data::model::region::{region_of, regions_adjacent};
use data::model::ticks::ms_to_ticks;
use network::server_packets as sp;

/// `ShuttleEngine.DELAY`, and the second between the door and the start.
const WAIT_MS: u64 = 15_000;
const START_MS: u64 = 1_000;
/// `new VehiclePathPoint(loc)`.
const MOVE_SPEED: i32 = 350;
const ROTATION_SPEED: i32 = 4000;
/// `RequestShuttleGetOn`: how near one must be.
const REACH: f64 = 1000.0;
/// How far outside a landing's door someone who logged out wakes.
const OUTSIDE: f64 = 120.0;
/// How often riders are moved along on the way, in ticks.
const STEP: u64 = 10;

type Point = (i32, i32, i32);

#[derive(Debug, Clone, Default, Component)]
pub(crate) struct Shuttle {
    /// `ShuttleData.xml` id.
    pub id: i32,
    /// `ShuttleEngine._cycle`: the next thing to do.
    pub cycle: u8,
    /// `ShuttleStop._isOpen`, and the tick it last changed.
    pub stops: [(bool, u64); 2],
    /// The way it is on: from, to, since when and for how long.
    pub way: Option<Way>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Way {
    from: Point,
    to: Point,
    start: u64,
    ticks: u64,
}

/// `ShuttleData.init`.
pub(crate) fn spawn_all(world: &mut World) {
    for i in 0..world.data.shuttles.shuttles.len() {
        let t = &world.data.shuttles.shuttles[i];
        if t.doors.len() < 2 || t.stops.len() < 2 || t.routes.len() < 2 {
            tracing::warn!("ShuttleData: shuttle {} is not complete.", t.id);
            continue;
        }
        let ((x, y, z), heading, id) = (t.location, t.heading, t.id);
        let oid = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        world.objects.spawn(
            oid,
            (
                Shuttle {
                    id,
                    stops: [(true, world.tick); 2],
                    ..Default::default()
                },
                Position { x, y, z, heading },
                RegionCell(region_of(x, y, z)),
            ),
        );
        world.shuttles.push(oid);
        run_engine(world, oid, START_MS);
    }
}

fn run_engine(world: &mut World, shuttle: i32, ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(ms),
        ScheduledTask::ShuttleEngine { shuttle },
    );
}

/// `ShuttleEngine.run`.
pub(crate) fn run_schedule(world: &mut World, shuttle: i32) {
    let Some(cycle) = world
        .objects
        .get_component_mut::<Shuttle>(&shuttle)
        .map(|s| {
            let now = s.cycle;
            s.cycle = (now + 1) % 6;
            now
        })
    else {
        return;
    };
    match cycle {
        0 => {
            set_doors(world, shuttle, [true, false]);
            run_engine(world, shuttle, WAIT_MS);
        }
        3 => {
            set_doors(world, shuttle, [false, true]);
            run_engine(world, shuttle, WAIT_MS);
        }
        1 | 4 => {
            set_doors(world, shuttle, [false, false]);
            run_engine(world, shuttle, START_MS);
        }
        _ => {
            let to = template(world, shuttle)
                .and_then(|t| t.routes.get(usize::from(cycle / 3)))
                .and_then(|route| route.last().copied());
            if let Some(to) = to {
                depart(world, shuttle, to);
            }
        }
    }
}

fn template(world: &World, shuttle: i32) -> Option<&data::shuttle_data::ShuttleTemplate> {
    let s = world.objects.get_component::<Shuttle>(&shuttle)?;
    world.data.shuttles.get(s.id)
}

/// The landings' doors, the lift's own, and `broadcastShuttleInfo`.
fn set_doors(world: &mut World, shuttle: i32, open: [bool; 2]) {
    let ids = template(world, shuttle).map_or_else(Vec::new, |t| t.doors.clone());
    for (id, open) in ids.into_iter().zip(open) {
        doors::set_door_by_id(world, id, open);
    }
    let tick = world.tick;
    if let Some(s) = world.objects.get_component_mut::<Shuttle>(&shuttle) {
        for (stop, open) in s.stops.iter_mut().zip(open) {
            if stop.0 != open {
                *stop = (open, tick);
            }
        }
    }
    broadcast_near(world, shuttle, &info(world, shuttle));
}

fn broadcast_near(world: &World, shuttle: i32, packet: &[u8]) {
    if let Some(at) = maybe_position(world, shuttle) {
        broadcast::broadcast_near_region(world, region_of(at.x, at.y, at.z), packet);
    }
}

/// `executePath`: every route is a single point.
fn depart(world: &mut World, shuttle: i32, to: Point) {
    let Some(at) = maybe_position(world, shuttle) else {
        return;
    };
    let from = (at.x, at.y, at.z);
    let distance = dist3d_xyz(from.0, from.1, from.2, to.0, to.1, to.2);
    let start = world.tick;
    if let Some(s) = world.objects.get_component_mut::<Shuttle>(&shuttle) {
        s.way = Some(Way {
            from,
            to,
            start,
            ticks: ms_to_ticks((distance / f64::from(MOVE_SPEED) * 1000.0) as u64).max(1),
        });
    }
    broadcast_near(world, shuttle, &moving(shuttle, to));
    schedule_step(world, shuttle);
}

fn moving(shuttle: i32, to: Point) -> Vec<u8> {
    sp::ex_shuttle_move(shuttle, MOVE_SPEED, ROTATION_SPEED, to)
}

fn way(world: &World, shuttle: i32) -> Option<Way> {
    world.objects.get_component::<Shuttle>(&shuttle)?.way
}

fn schedule_step(world: &mut World, shuttle: i32) {
    if let Some(way) = way(world, shuttle) {
        let next = (world.tick + STEP).min(way.start + way.ticks);
        world
            .scheduler
            .schedule(next, ScheduledTask::ShuttleStep { shuttle });
    }
}

/// `Vehicle.updatePosition`: the lift and everyone in it are a bit further,
/// or there.
pub(crate) fn handle_step(world: &mut World, shuttle: i32) {
    let Some(way) = way(world, shuttle) else {
        return;
    };
    let t = ((world.tick - way.start) as f64 / way.ticks as f64).min(1.0);
    let along = |a: i32, b: i32| a + (f64::from(b - a) * t).round() as i32;
    let at = (
        along(way.from.0, way.to.0),
        along(way.from.1, way.to.1),
        along(way.from.2, way.to.2),
    );
    set_position(world, shuttle, at);
    // `setXYZ` moves the lift into the world region of its new height (the
    // Cruma lift spans four 2000-unit layers).
    if let Some(c) = world.objects.get_component_mut::<RegionCell>(&shuttle) {
        c.0 = region_of(at.0, at.1, at.2);
    }
    for rider in airships::riders(world, shuttle) {
        set_position(world, rider, at);
        visibility::update_region(world, rider);
        zones::revalidate_zone(world, rider, false);
    }
    if t < 1.0 {
        schedule_step(world, shuttle);
        return;
    }
    if let Some(s) = world.objects.get_component_mut::<Shuttle>(&shuttle) {
        s.way = None;
    }
    run_schedule(world, shuttle);
}

/// `ExShuttleInfo`.
fn info(world: &World, shuttle: i32) -> Vec<u8> {
    let at = maybe_position(world, shuttle).map_or((0, 0, 0), |p| (p.x, p.y, p.z));
    let heading = world
        .objects
        .get_component::<Position>(&shuttle)
        .map_or(0, |p| p.heading);
    let (Some(t), Some(s)) = (
        template(world, shuttle),
        world.objects.get_component::<Shuttle>(&shuttle),
    ) else {
        return sp::ex_shuttle_info(shuttle, at, heading, 0, &[]);
    };
    let stops: Vec<_> = t
        .stops
        .iter()
        .zip(s.stops)
        .map(|(stop, (open, since))| (stop, open, world.tick - since <= ms_to_ticks(1000)))
        .collect();
    sp::ex_shuttle_info(shuttle, at, heading, t.id, &stops)
}

/// `Shuttle.sendInfo`, and where it is going.
pub(crate) fn description(world: &World, shuttle: i32) -> Vec<Vec<u8>> {
    let mut out = vec![info(world, shuttle)];
    out.extend(way(world, shuttle).map(|way| moving(shuttle, way.to)));
    out
}

/// The lifts a player in `region` sees.
pub(crate) fn visible_from(world: &World, region: data::model::region::RegionKey) -> Vec<i32> {
    world
        .shuttles
        .iter()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<RegionCell>(oid)
                .is_some_and(|c| regions_adjacent(c.0, region))
        })
        .collect()
}

pub(crate) fn is_shuttle(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Shuttle>(&oid)
}

/// `Player.getShuttle()`.
pub(crate) fn shuttle_of(world: &World, player: i32) -> Option<i32> {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .map(|v| v.boat_object_id)
        .filter(|&s| is_shuttle(world, s))
}

/// `isInBoat() || isInAirShip()`.
pub(crate) fn in_boat_or_air_ship(world: &World, player: i32) -> bool {
    world.objects.has_component::<InVehicle>(&player) && shuttle_of(world, player).is_none()
}

fn distance(world: &World, shuttle: i32, (x, y, z): Point) -> f64 {
    maybe_position(world, shuttle).map_or(f64::MAX, |p| dist3d_xyz(p.x, p.y, p.z, x, y, z))
}

/// `RequestShuttleGetOn` (ex 0x7C): onto the nearest lift, at that place in
/// it.
pub(crate) fn handle_get_on(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([_, x, y, z]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(at) = maybe_position(world, player) else {
        return;
    };
    if world.objects.has_component::<InVehicle>(&player) || helpers::instance_of(world, player) != 0
    {
        return;
    }
    let shuttle = world
        .shuttles
        .iter()
        .map(|&s| (s, distance(world, s, (at.x, at.y, at.z))))
        .filter(|&(_, d)| d < REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((shuttle, _)) = shuttle else {
        return;
    };
    world.objects.add_components(
        &player,
        InVehicle {
            boat_object_id: shuttle,
            seat_x: x,
            seat_y: y,
            seat_z: z,
        },
    );
    world.objects.remove_component::<Movement>(&player);
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_shuttle_get_on_off(player, shuttle, (x, y, z), true),
    );
    if let Some(p) = maybe_position(world, shuttle) {
        put(world, player, (p.x, p.y, p.z));
    }
}

fn put(world: &mut World, player: i32, at: Point) {
    set_position(world, player, at);
    visibility::update_region(world, player);
    zones::revalidate_zone(world, player, true);
}

/// `RequestShuttleGetOff` (ex 0x7D): off, at that place in the world.
pub(crate) fn handle_get_off(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([_, x, y, z]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(shuttle) = shuttle_of(world, player) else {
        return;
    };
    if distance(world, shuttle, (x, y, z)) >= REACH {
        let seat = super::airships::seat_of(world, player);
        helpers::send_to_player(
            world,
            player,
            sp::ex_shuttle_get_on_off(player, shuttle, seat, true),
        );
        return;
    }
    world.objects.remove_component::<InVehicle>(&player);
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_shuttle_get_on_off(player, shuttle, (x, y, z), false),
    );
    put(world, player, (x, y, z));
}

fn set_seat(world: &mut World, player: i32, (x, y, z): Point) {
    if let Some(v) = world.objects.get_component_mut::<InVehicle>(&player) {
        (v.seat_x, v.seat_y, v.seat_z) = (x, y, z);
    }
}

fn heading(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Position>(&oid)
        .map_or(0, |p| p.heading)
}

/// `MoveToLocationInShuttle` (ex 0x7E).
pub(crate) fn handle_move(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([_, tx, ty, tz, ox, oy, oz]) = r.read_i32_array::<7>() else {
        return;
    };
    let Some(shuttle) = shuttle_of(world, player) else {
        helpers::send_action_failed(world, client_id);
        return;
    };
    if (tx, ty, tz) == (ox, oy, oz) {
        let stop = sp::ex_stop_move_in_shuttle(
            player,
            shuttle,
            super::airships::seat_of(world, player),
            heading(world, player),
        );
        helpers::send_to_player(world, player, stop);
        return;
    }
    // The bow swing, then `isSitting() || isMovementDisabled()`.
    if crate::game_loop::space::boats::deck_walk_refused(world, player) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    set_seat(world, player, (tx, ty, tz));
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_move_to_location_in_shuttle(player, shuttle, (tx, ty, tz), (ox, oy, oz)),
    );
}

/// `CannotMoveAnymoreInShuttle` (ex 0x7F).
pub(crate) fn handle_cannot_move(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([shuttle, x, y, z, heading]) = r.read_i32_array::<5>() else {
        return;
    };
    if shuttle_of(world, player) != Some(shuttle) {
        return;
    }
    set_seat(world, player, (x, y, z));
    if let Some(p) = world.objects.get_component_mut::<Position>(&player) {
        p.heading = heading;
    }
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_stop_move_in_shuttle(player, shuttle, (x, y, z), heading),
    );
}

/// `Player.deleteMe` → `oustPlayer`: they wake outside the door of the landing
/// the lift stands at or goes to.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    let Some(shuttle) = shuttle_of(world, player) else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&player);
    let landing = way(world, shuttle)
        .map(|way| way.to)
        .or_else(|| maybe_position(world, shuttle).map(|p| (p.x, p.y, p.z)));
    let Some(landing) = landing else {
        return;
    };
    let at = outside(world, shuttle, landing).unwrap_or(landing);
    set_position(world, player, at);
}

/// Beyond the door that opens at this height, as seen from the lift.
fn outside(world: &World, shuttle: i32, landing: Point) -> Option<Point> {
    let door = template(world, shuttle)?
        .doors
        .iter()
        .filter_map(|&id| world.data.door_data.get(id))
        .min_by_key(|d| (d.z - landing.2).abs())?;
    let (dx, dy) = (f64::from(door.x - landing.0), f64::from(door.y - landing.1));
    let far = dx.hypot(dy);
    if far < 1.0 {
        return None;
    }
    let k = (far + OUTSIDE) / far;
    Some((
        landing.0 + (dx * k) as i32,
        landing.1 + (dy * k) as i32,
        door.z,
    ))
}
