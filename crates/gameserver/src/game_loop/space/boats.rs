use crate::game_loop::character::inventory::send_inventory_update;
use crate::game_loop::space::distance::{dist3d_xyz, distance_2d_xy};
use crate::game_loop::space::position::{maybe_position, region_cell_of, set_position};
use commons::number::ToNumber;
use data::enums::ChatType;
use data::model::boat;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::space::{Position, RegionCell};
use data::model::region::region_of;
use network::server_packets as sp;

use crate::game_loop::helpers::{player_and_fields, send_sm_bare_to_player, send_to_player};
use crate::game_loop::net::broadcast;
use data::model::ticks::ms_to_ticks;

fn vp(x: i32, y: i32, z: i32, move_speed: i32, rotation_speed: i32) -> boat::VehiclePathPoint {
    boat::VehiclePathPoint {
        x,
        y,
        z,
        move_speed,
        rotation_speed,
        dock: false,
        schedule: None,
        starts_path: false,
    }
}

fn first(point: boat::VehiclePathPoint) -> boat::VehiclePathPoint {
    boat::VehiclePathPoint {
        starts_path: true,
        ..point
    }
}

fn dka(
    x: i32,
    y: i32,
    z: i32,
    move_speed: i32,
    rotation_speed: i32,
    schedule: u16,
) -> boat::VehiclePathPoint {
    boat::VehiclePathPoint {
        dock: true,
        schedule: Some(schedule),
        ..vp(x, y, z, move_speed, rotation_speed)
    }
}

const DWELL_MS: u64 = 60_000;

const BOAT_CHAR_ID: i32 = 801;

fn stage(messages: &[u32], then_ms: u64) -> boat::DwellStage {
    boat::DwellStage {
        messages: messages.to_vec(),
        then_ms,
    }
}

fn shouts(list: &[(u64, &[u32])]) -> Vec<(u64, Vec<u32>)> {
    list.iter()
        .map(|&(delay, ids)| (delay, ids.to_vec()))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn ten_minute_dwell(
    fare: boat::Fare,
    voyage: &[(u64, &[u32])],
    arrival: &[u32],
    leave_5min: &[u32],
    leave_1min: &[u32],
    leaving_soon: &[u32],
    leaving_now: &[u32],
    busy: Option<u32>,
    sound: boat::ShipSound,
) -> boat::DockSchedule {
    boat::DockSchedule {
        char_id: BOAT_CHAR_ID,
        fare,
        voyage: shouts(voyage),
        busy,
        sound: Some(sound),
        stages: vec![
            stage(arrival, 300_000),
            stage(leave_5min, 240_000),
            stage(leave_1min, 40_000),
            stage(leaving_soon, 20_000),
            stage(leaving_now, 0),
        ],
    }
}

fn three_minute_dwell(
    fare: boat::Fare,
    arrival: &[u32],
    leaving: &[u32],
    busy: Option<u32>,
) -> boat::DockSchedule {
    boat::DockSchedule {
        char_id: BOAT_CHAR_ID,
        fare,
        voyage: Vec::new(),
        busy,
        sound: Some(boat::ShipSound::Docks),
        stages: vec![stage(arrival, 180_000), stage(leaving, 0)],
    }
}

// (delay from departure, message ids).
const V_GLUDIN_TO_RUNE: &[(u64, &[u32])] = &[
    (250_000, &[1634]),
    (550_000, &[1635]),
    (850_000, &[1636]),
    (1_090_000, &[1637]),
];
const V_RUNE_TO_GLUDIN: &[(u64, &[u32])] = &[
    (60_000, &[1630]),
    (360_000, &[1631]),
    (660_000, &[1632]),
    (900_000, &[1633]),
];
const V_INNADRIL_TOUR: &[(u64, &[u32])] = &[
    (650_000, &[1171]),
    (950_000, &[1172]),
    (1_250_000, &[1173]),
    (1_550_000, &[1174]),
    (1_790_000, &[1175]),
];

/// Message 1629 (bound for Rune) replaces 1624, which names Gludin on the ferry
/// leaving for Rune. The Gludin "make haste" line 1628 stays, as the client has
/// no Rune one.
fn gludin_rune() -> boat::RouteDef {
    let gludin = ten_minute_dwell(
        boat::Fare {
            ticket_item_id: 7905,
            oust: (-90015, 150_422, -3610),
        },
        V_GLUDIN_TO_RUNE,
        &[986, 1625],
        &[1626],
        &[1627],
        &[1628],
        &[1629],
        Some(1618),
        boat::ShipSound::Boat,
    );
    let rune = ten_minute_dwell(
        boat::Fare {
            ticket_item_id: 7904,
            oust: (34513, -38009, -3640),
        },
        V_RUNE_TO_GLUDIN,
        &[1620, 980],
        &[1621],
        &[1622],
        &[1623],
        &[1624],
        Some(1619),
        boat::ShipSound::Boat,
    );
    boat::RouteDef {
        waypoints: vec![
            first(vp(-95686, 155_514, -3610, 150, 800)),
            vp(-98112, 159_040, -3610, 150, 800),
            vp(-104_192, 160_608, -3610, 200, 1800),
            vp(-109_952, 159_616, -3610, 250, 1800),
            vp(-112_768, 154_784, -3610, 290, 1800),
            vp(-114_688, 139_040, -3610, 290, 1800),
            vp(-115_232, 134_368, -3610, 290, 1800),
            vp(-113_888, 121_696, -3610, 290, 1800),
            vp(-107_808, 104_928, -3610, 290, 1800),
            vp(-97152, 75520, -3610, 290, 800),
            vp(-85536, 67264, -3610, 290, 1800),
            vp(-64640, 55840, -3610, 290, 1800),
            vp(-60096, 44672, -3610, 290, 1800),
            vp(-52672, 37440, -3610, 290, 1800),
            vp(-46144, 33184, -3610, 290, 1800),
            vp(-36096, 24928, -3610, 290, 1800),
            vp(-33792, 8448, -3610, 290, 1800),
            vp(-23776, 3424, -3610, 290, 1000),
            vp(-12000, -1760, -3610, 290, 1000),
            vp(672, 480, -3610, 290, 1800),
            vp(15488, 200, -3610, 290, 1000),
            vp(24736, 164, -3610, 290, 1000),
            vp(32192, -1156, -3610, 290, 1000),
            vp(39200, -8032, -3610, 270, 1000),
            vp(44320, -25152, -3610, 270, 1000),
            vp(40576, -31616, -3610, 250, 800),
            vp(36819, -35315, -3610, 220, 800),
            first(dka(34381, -37680, -3610, 200, 800, 1)),
            first(vp(32750, -39300, -3610, 150, 800)),
            vp(27440, -39328, -3610, 180, 1000),
            vp(21456, -34272, -3610, 200, 1000),
            vp(6608, -29520, -3610, 250, 800),
            vp(4160, -27828, -3610, 270, 800),
            vp(2432, -25472, -3610, 270, 1000),
            vp(-8000, -16272, -3610, 220, 1000),
            vp(-18976, -9760, -3610, 290, 800),
            vp(-23776, 3408, -3610, 290, 800),
            vp(-33792, 8432, -3610, 290, 800),
            vp(-36096, 24912, -3610, 290, 800),
            vp(-46144, 33184, -3610, 290, 800),
            vp(-52688, 37440, -3610, 290, 800),
            vp(-60096, 44672, -3610, 290, 800),
            vp(-64640, 55840, -3610, 290, 800),
            vp(-85552, 67248, -3610, 290, 800),
            vp(-97168, 85264, -3610, 290, 800),
            vp(-107_824, 104_912, -3610, 290, 800),
            vp(-102_151, 135_704, -3610, 290, 800),
            vp(-96686, 140_595, -3610, 290, 800),
            vp(-95686, 147_717, -3610, 250, 800),
            vp(-95686, 148_218, -3610, 200, 800),
            first(dka(-95686, 150_514, -3610, 150, 800, 0)),
        ],
        schedules: vec![gludin, rune],
    }
}

fn innadril_tour() -> boat::RouteDef {
    let innadril = ten_minute_dwell(
        boat::Fare {
            ticket_item_id: 0,
            oust: (107_092, 219_098, -3952),
        },
        V_INNADRIL_TOUR,
        &[998],
        &[999],
        &[1000],
        &[1001],
        &[1002],
        None,
        boat::ShipSound::Docks,
    );
    boat::RouteDef {
        waypoints: vec![
            first(vp(105_129, 226_240, -3610, 150, 800)),
            vp(90604, 238_797, -3610, 150, 800),
            vp(74853, 237_943, -3610, 150, 800),
            vp(68207, 235_399, -3610, 150, 800),
            vp(63226, 230_487, -3610, 150, 800),
            vp(61843, 224_797, -3610, 150, 800),
            vp(61822, 203_066, -3610, 150, 800),
            vp(59051, 197_685, -3610, 150, 800),
            vp(54048, 195_298, -3610, 150, 800),
            vp(41609, 195_687, -3610, 150, 800),
            vp(35821, 200_284, -3610, 150, 800),
            vp(35567, 205_265, -3610, 150, 800),
            vp(35617, 222_471, -3610, 150, 800),
            vp(37932, 226_588, -3610, 150, 800),
            vp(42932, 229_394, -3610, 150, 800),
            vp(74324, 245_231, -3610, 150, 800),
            vp(81872, 250_314, -3610, 150, 800),
            vp(101_692, 249_882, -3610, 150, 800),
            vp(107_907, 256_073, -3610, 150, 800),
            vp(112_317, 257_133, -3610, 150, 800),
            vp(126_273, 255_313, -3610, 150, 800),
            vp(128_067, 250_961, -3610, 150, 800),
            vp(128_520, 238_249, -3610, 150, 800),
            vp(126_428, 235_072, -3610, 150, 800),
            vp(121_843, 234_656, -3610, 150, 800),
            vp(120_096, 234_268, -3610, 150, 800),
            vp(118_572, 233_046, -3610, 150, 800),
            vp(117_671, 228_951, -3610, 150, 800),
            vp(115_936, 226_540, -3610, 150, 800),
            vp(113_628, 226_240, -3610, 150, 800),
            vp(111_300, 226_240, -3610, 150, 800),
            dka(111_264, 226_240, -3610, 150, 800, 0),
        ],
        schedules: vec![innadril],
    }
}

/// Each harbor's second arrival line names the other harbor, as intended.
fn rune_primeval() -> boat::RouteDef {
    let primeval = three_minute_dwell(
        boat::Fare {
            ticket_item_id: 8924,
            oust: (10447, -24982, -3664),
        },
        &[1988, 1989],
        &[1990],
        None,
    );
    let rune = three_minute_dwell(
        boat::Fare {
            ticket_item_id: 8925,
            oust: (34513, -38009, -3640),
        },
        &[1620, 1991],
        &[1992],
        Some(1993),
    );
    boat::RouteDef {
        waypoints: vec![
            first(vp(32750, -39300, -3610, 180, 800)),
            vp(27440, -39328, -3610, 250, 1000),
            vp(19616, -39360, -3610, 270, 1000),
            vp(3840, -38528, -3610, 270, 1000),
            vp(1664, -37120, -3610, 270, 1000),
            vp(896, -34560, -3610, 180, 1800),
            vp(832, -31104, -3610, 180, 180),
            vp(2240, -29132, -3610, 150, 1800),
            vp(4160, -27828, -3610, 150, 1800),
            vp(5888, -27279, -3610, 150, 1800),
            vp(7000, -27279, -3610, 150, 1800),
            dka(10342, -27279, -3610, 150, 1800, 0),
            first(vp(15528, -27279, -3610, 180, 800)),
            vp(22304, -29664, -3610, 290, 800),
            vp(33824, -26880, -3610, 290, 800),
            vp(38848, -21792, -3610, 240, 1200),
            vp(43424, -22080, -3610, 180, 1800),
            vp(44320, -25152, -3610, 180, 1800),
            vp(40576, -31616, -3610, 250, 800),
            vp(36819, -35315, -3610, 220, 800),
            first(dka(34381, -37680, -3610, 220, 800, 1)),
        ],
        schedules: vec![primeval, rune],
    }
}

pub(crate) fn spawn_boats(world: &mut World) {
    if !world.cfg.general.allow_boat {
        tracing::info!("BoatManager: disabled by AllowBoat.");
        return;
    }
    for (def, heading) in [
        (gludin_rune(), 16723),
        (innadril_tour(), 32768),
        (rune_primeval(), 40785),
    ] {
        let route = world.boat_routes.register(def);
        let oid = place_new_boat(world, route, heading);
        // The boot anchorage starts at the harbor's second stage, with no
        // "arrived" shout.
        world.scheduler.schedule(
            world.tick + ms_to_ticks(BOOT_ENGINE_DELAY_MS),
            ScheduledTask::BoatDwellStage {
                boat_object_id: oid,
                stage: 1,
            },
        );
    }
}

const BOOT_ENGINE_DELAY_MS: u64 = 180_000;

#[cfg(test)]
pub(crate) fn spawn_boat(world: &mut World, route: boat::RouteId, heading: i32) -> i32 {
    let oid = place_new_boat(world, route, heading);
    let start = world.boat_routes.get(route).waypoints.last().copied();
    if start.is_some_and(|p| p.dock) {
        begin_dwell(world, oid);
    } else {
        move_to_next(world, oid);
    }
    oid
}

fn place_new_boat(world: &mut World, route: boat::RouteId, heading: i32) -> i32 {
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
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
                heading,
                moving: false,
                waiting: false,
                from: (start.x, start.y, start.z),
                start_tick: world.tick,
                travel_ticks: 0,
                busy_polls: 0,
            },
            Position {
                x: start.x,
                y: start.y,
                z: start.z,
                heading,
            },
            RegionCell(region_of(start.x, start.y, start.z)),
        ),
    );
    world.boats.push(oid);
    let info = sp::vehicle_info(oid, start.x, start.y, start.z, heading);
    broadcast::broadcast_near_region(world, region_of(start.x, start.y, start.z), &info);
    oid
}

pub(crate) fn seen_from(
    world: &World,
    vehicles: &[i32],
    region: data::model::region::RegionKey,
) -> Vec<i32> {
    vehicles
        .iter()
        .copied()
        .filter(|&oid| {
            region_cell_of(world, oid)
                .is_some_and(|cell| data::model::region::regions_adjacent(cell, region))
        })
        .collect()
}

pub(crate) fn vehicle_of(world: &World, player: i32) -> Option<i32> {
    let ride = world.comp_opt::<boat::InVehicle>(player)?;
    Some(ride.boat_object_id)
}

pub(crate) fn description(world: &World, boat_oid: i32) -> Vec<Vec<u8>> {
    let (Some(pos), Some(b)) = (
        maybe_position(world, boat_oid),
        world.objects.get_component::<boat::Boat>(&boat_oid),
    ) else {
        return Vec::new();
    };
    let mut out = vec![sp::vehicle_info(boat_oid, pos.x, pos.y, pos.z, b.heading)];
    if b.moving
        && let Some(t) = target_of(world, boat_oid)
    {
        out.push(sp::vehicle_departure(boat_oid, &t));
    }
    out
}

fn target_of(world: &World, boat_oid: i32) -> Option<boat::VehiclePathPoint> {
    let b = world.objects.get_component::<boat::Boat>(&boat_oid)?;
    Some(b.target(world.boat_routes.get(b.route)))
}

fn advance_boat(world: &mut World, boat_oid: i32) {
    if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
        b.advance(world.boat_routes.get(b.route));
    }
}

fn begin_dwell(world: &mut World, boat_oid: i32) {
    let has_schedule = target_of(world, boat_oid).is_some_and(|wp| wp.schedule.is_some());
    if has_schedule {
        run_dwell_stage(world, boat_oid, 0);
    } else {
        schedule_depart(world, boat_oid);
    }
}

fn next_dock(world: &World, boat_oid: i32) -> Option<(i32, i32)> {
    let boat = world.objects.get_component::<boat::Boat>(&boat_oid)?;
    let waypoints = &world.boat_routes.get(boat.route).waypoints;
    let n = waypoints.len();
    (1..=n)
        .map(|i| waypoints[(boat.leg + i) % n])
        .find(|wp| wp.dock)
        .map(|wp| (wp.x, wp.y))
}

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

    let here = (dock.x, dock.y);
    let there = next_dock(world, boat_oid).unwrap_or(here);
    for &mid in &stage.messages {
        let say = sp::creature_say_system(ChatType::Boat, sched.char_id, mid.to_i32());
        broadcast_around(world, here, there, &say);
    }
    let then_ms = stage.then_ms;
    let is_last = stage_idx + 1 >= sched.stages.len();

    if is_last {
        depart(world, boat_oid);
    } else {
        let fire_at = world.tick + ms_to_ticks(then_ms);
        world.scheduler.schedule(
            fire_at,
            ScheduledTask::BoatDwellStage {
                boat_object_id: boat_oid,
                stage: stage_idx + 1,
            },
        );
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

/// The fare is charged while still docked, before the ferry is set moving.
pub(crate) fn depart(world: &mut World, boat_oid: i32) {
    // Read the departing dock's data before advancing off it.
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
        ship_sound(world, boat_oid);
        pay_for_ride(world, boat_oid, *fare);
    }
    advance_boat(world, boat_oid);
    move_to_next(world, boat_oid);
    if let Some((schedule, _, delays)) = dock_info {
        for (shout, delay_ms) in delays.into_iter().enumerate() {
            let fire_at = world.tick + ms_to_ticks(delay_ms);
            world.scheduler.schedule(
                fire_at,
                ScheduledTask::BoatVoyageShout {
                    boat_object_id: boat_oid,
                    schedule,
                    shout: shout.to_u16(),
                },
            );
        }
    }
}

pub(crate) fn handle_voyage_shout(world: &mut World, boat_oid: i32, schedule: u16, shout: u16) {
    let Some(boat) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    // A ferry stopped off a busy harbor is still on its voyage, and its lines
    // go out.
    if !boat.moving && !boat.waiting {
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
        let say = sp::creature_say_system(ChatType::Boat, BOAT_CHAR_ID, mid.to_i32());
        broadcast_to_route_docks(world, boat_oid, &say);
    }
}

fn broadcast_to_route_docks(world: &World, boat_oid: i32, packet: &[u8]) {
    let Some(boat) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    let docks: Vec<(i32, i32)> = world
        .boat_routes
        .get(boat.route)
        .waypoints
        .iter()
        .filter(|w| w.dock)
        .map(|w| (w.x, w.y))
        .collect();
    let radius = f64::from(world.cfg.general.boat_broadcast_radius);
    for oid in world.in_game_player_oids() {
        if near_any(world, oid, &docks, radius) {
            send_to_player(world, oid, packet.to_vec());
            crate::game_loop::social::chat::snoop::mirror_say(world, oid, packet);
        }
    }
}

fn broadcast_around(world: &World, point1: (i32, i32), point2: (i32, i32), packet: &[u8]) {
    let radius = f64::from(world.cfg.general.boat_broadcast_radius);
    for oid in world.in_game_player_oids() {
        if near_any(world, oid, &[point1, point2], radius) {
            send_to_player(world, oid, packet.to_vec());
            crate::game_loop::social::chat::snoop::mirror_say(world, oid, packet);
        }
    }
}

fn near_any(world: &World, oid: i32, points: &[(i32, i32)], radius: f64) -> bool {
    maybe_position(world, oid).is_some_and(|p| {
        points
            .iter()
            .any(|&(x, y)| f64::from(p.x - x).hypot(f64::from(p.y - y)) < radius)
    })
}

fn pay_for_ride(world: &mut World, boat_oid: i32, fare: boat::Fare) {
    if fare.ticket_item_id == 0 {
        return;
    }
    let riders: Vec<i32> = riders(world, boat_oid);
    for player in riders {
        let changes = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&player)
            .map_or_default(|inv| inv.remove_item(fare.ticket_item_id, 1));
        if changes.is_empty() {
            send_sm_bare_to_player(
                world,
                player,
                sp::sm_ids::YOU_DO_NOT_POSSESS_THE_CORRECT_TICKET_TO_BOARD_THE_BOAT,
            );
            oust_rider(world, player, boat_oid, fare);
        } else {
            send_inventory_update(world, player, &changes);
        }
    }
}

pub(crate) fn riders(world: &mut World, boat_oid: i32) -> Vec<i32> {
    let mut riders = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &boat::InVehicle)>(|(p, v)| {
            if v.boat_object_id == boat_oid {
                riders.push(p.object_id);
            }
        });
    riders
}

pub(super) fn carry_riders(world: &mut World, vehicle: i32, to: (i32, i32, i32)) {
    for rider in riders(world, vehicle) {
        crate::game_loop::space::position::set_position(world, rider, to);
        crate::game_loop::space::visibility::update_region(world, rider);
        crate::game_loop::space::zones::revalidate_zone(world, rider, false);
    }
}

fn oust_rider(world: &mut World, player: i32, boat_oid: i32, fare: boat::Fare) {
    world.objects.remove_component::<boat::InVehicle>(&player);
    let off = sp::get_off_vehicle(player, boat_oid, fare.oust);
    broadcast::broadcast_including_self(world, player, &off);
    let (x, y, z) = fare.oust;
    crate::game_loop::death::teleport_player(world, player, x, y, z);
}

fn move_to_next(world: &mut World, boat_oid: i32) {
    let Some((target, cur)) = target_of(world, boat_oid).zip(maybe_position(world, boat_oid))
    else {
        return;
    };
    let heading = if distance_2d_xy(target.x, target.y, cur.x, cur.y) > 1.0 {
        data::model::movement::calculate_heading(
            f64::from(target.x - cur.x),
            f64::from(target.y - cur.y),
        )
    } else {
        cur.heading
    };
    let dist = distance_2d_xy(target.x, target.y, cur.x, cur.y);
    let travel_ms = (dist / f64::from(target.move_speed.max(1)) * 1000.0)
        .max(100.0)
        .to_i64();
    let travel_ticks = ms_to_ticks(travel_ms);
    let tick = world.tick;
    let mut leg = 0;
    if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
        b.heading = heading;
        b.moving = true;
        b.from = (cur.x, cur.y, cur.z);
        b.start_tick = tick;
        b.travel_ticks = travel_ticks;
        leg = b.leg;
    }
    if let Some(p) = world.objects.get_component_mut::<Position>(&boat_oid) {
        p.heading = heading;
    }

    if target.starts_path {
        broadcast::broadcast_near_region(
            world,
            region_of(cur.x, cur.y, cur.z),
            &sp::vehicle_started(boat_oid, 1),
        );
    }
    let departure = sp::vehicle_departure(boat_oid, &target);
    broadcast::broadcast_near_region(world, region_of(cur.x, cur.y, cur.z), &departure);

    world.scheduler.schedule(
        tick + travel_ticks,
        ScheduledTask::BoatArrive {
            boat_object_id: boat_oid,
        },
    );
    schedule_step(world, boat_oid, leg);
}

const STEP: u64 = 10;

fn schedule_step(world: &mut World, boat_oid: i32, leg: usize) {
    let Some(b) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    let next = world.tick + STEP;
    if next < b.start_tick + b.travel_ticks {
        world.scheduler.schedule(
            next,
            ScheduledTask::BoatStep {
                boat_object_id: boat_oid,
                leg: leg.to_u16(),
            },
        );
    }
}

pub(crate) fn handle_step(world: &mut World, boat_oid: i32, leg: u16) {
    let Some(b) = world
        .objects
        .get_component::<boat::Boat>(&boat_oid)
        .copied()
    else {
        return;
    };
    if !b.moving || b.leg != usize::from(leg) {
        return;
    }
    let target = b.target(world.boat_routes.get(b.route));
    let at = b.along((target.x, target.y, target.z), world.tick);
    place_vehicle(world, boat_oid, at, description);
    move_passengers(world, boat_oid, at.0, at.1, at.2);
    schedule_step(world, boat_oid, b.leg);
}

pub(super) fn place_vehicle(
    world: &mut World,
    vehicle: i32,
    at: (i32, i32, i32),
    describe: fn(&World, i32) -> Vec<Vec<u8>>,
) {
    set_position(world, vehicle, at);
    let new = region_of(at.0, at.1, at.2);
    let old = world
        .objects
        .get_component_mut::<RegionCell>(&vehicle)
        .map(|cell| std::mem::replace(&mut cell.0, new));
    if let Some(old) = old.filter(|&old| old != new) {
        let aboard = riders(world, vehicle);
        let packets = describe(world, vehicle);
        crate::game_loop::space::visibility::vehicle_changed_region(
            world,
            vehicle,
            (old, new),
            &aboard,
            &packets,
        );
    }
}

pub(crate) fn handle_arrive(world: &mut World, boat_oid: i32) {
    let Some(target) = target_of(world, boat_oid) else {
        return;
    };
    let heading = world
        .objects
        .get_component::<boat::Boat>(&boat_oid)
        .map_or(0, |b| b.heading);
    place_vehicle(world, boat_oid, (target.x, target.y, target.z), description);
    let info = sp::vehicle_info(boat_oid, target.x, target.y, target.z, heading);
    broadcast::broadcast_near_region(world, region_of(target.x, target.y, target.z), &info);

    move_passengers(world, boat_oid, target.x, target.y, target.z);

    if target.dock {
        if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
            b.moving = false;
        }
        begin_dwell(world, boat_oid);
        ship_sound(world, boat_oid);
    } else {
        if wait_off_busy_harbor(world, boat_oid) {
            return;
        }
        advance_boat(world, boat_oid);
        move_to_next(world, boat_oid);
    }
}

fn wait_off_busy_harbor(world: &mut World, boat_oid: i32) -> bool {
    let Some(b) = world
        .objects
        .get_component::<boat::Boat>(&boat_oid)
        .copied()
    else {
        return false;
    };
    let route = world.boat_routes.get(b.route);
    let next = route.waypoints[(b.leg + 1) % route.waypoints.len()];
    let busy_line = if next.dock {
        route.schedule_of(&next).and_then(|s| s.busy)
    } else {
        None
    };
    let occupied = busy_line.is_some()
        && world.boats.iter().any(|&other| {
            other != boat_oid
                && world
                    .objects
                    .get_component::<boat::Boat>(&other)
                    .is_some_and(|o| !o.moving)
                && maybe_position(world, other).is_some_and(|p| (p.x, p.y) == (next.x, next.y))
        });
    let Some(line) = busy_line.filter(|_| occupied) else {
        if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
            b.busy_polls = 0;
            b.waiting = false;
        }
        return false;
    };
    if b.busy_polls == 0 {
        let say = sp::creature_say_system(ChatType::Boat, BOAT_CHAR_ID, line.to_i32());
        broadcast_to_route_docks(world, boat_oid, &say);
    }
    if let Some(b) = world.objects.get_component_mut::<boat::Boat>(&boat_oid) {
        // Not moving while it waits, so riders may step off as at any stop.
        b.moving = false;
        b.waiting = true;
        b.busy_polls = if b.busy_polls >= 35 {
            0
        } else {
            b.busy_polls + 1
        };
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(BUSY_POLL_MS),
        ScheduledTask::BoatArrive {
            boat_object_id: boat_oid,
        },
    );
    true
}

const BUSY_POLL_MS: u64 = 5_000;

fn ship_sound(world: &World, boat_oid: i32) {
    let Some(dock) = target_of(world, boat_oid) else {
        return;
    };
    let Some(b) = world.objects.get_component::<boat::Boat>(&boat_oid) else {
        return;
    };
    let Some(sound) = world
        .boat_routes
        .get(b.route)
        .schedule_of(&dock)
        .and_then(|s| s.sound)
    else {
        return;
    };
    let pkt = sp::play_ship_sound(boat_oid, dock.x, dock.y, dock.z);
    match sound {
        boat::ShipSound::Boat => {
            if let Some(cell) = world.objects.get_component::<RegionCell>(&boat_oid) {
                broadcast::broadcast_near_region(world, cell.0, &pkt);
            }
        }
        boat::ShipSound::Docks => broadcast_to_route_docks(world, boat_oid, &pkt),
    }
}

/// The deck seat is only what clients are told; it is not added to the world
/// position.
fn move_passengers(world: &mut World, boat_oid: i32, bx: i32, by: i32, bz: i32) {
    for player_oid in riders(world, boat_oid) {
        set_position(world, player_oid, (bx, by, bz));
        crate::game_loop::space::visibility::update_region(world, player_oid);
        crate::game_loop::space::zones::revalidate_zone(world, player_oid, false);
    }
}

/// `seat` is relative to the boat: the player's world position becomes the
/// boat's, and they are in a peace zone while aboard.
pub(crate) fn board(world: &mut World, player: i32, boat_oid: i32, seat: (i32, i32, i32)) {
    let aboard = world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .map(|v| v.boat_object_id);
    let state = boat_state(world, boat_oid);
    let allowed = match aboard {
        // Someone riding an airship or lift is refused, or they would be aboard
        // both.
        Some(current) => current == boat_oid && state.is_some(),
        None => state.is_some_and(|(bx, by, bz, moving)| {
            !moving
                && maybe_position(world, player)
                    .is_some_and(|pp| dist3d_xyz(pp.x, pp.y, pp.z, bx, by, bz) <= 1000.0)
        }),
    };
    let Some((bx, by, bz, _)) = state.filter(|_| allowed) else {
        send_to_player(world, player, sp::action_failed());
        return;
    };
    world.objects.add_components(
        &player,
        boat::InVehicle {
            boat_object_id: boat_oid,
            seat_x: seat.0,
            seat_y: seat.1,
            seat_z: seat.2,
        },
    );
    let pkt = sp::get_on_vehicle(player, boat_oid, seat);
    broadcast::broadcast_including_self(world, player, &pkt);
    set_position(world, player, (bx, by, bz));
    crate::game_loop::space::visibility::update_region(world, player);
    crate::game_loop::space::zones::revalidate_zone(world, player, true);
}

/// The stop on deck goes out first, then `ActionFailed` to the player and
/// `GetOffVehicle` to everyone.
pub(crate) fn disembark(world: &mut World, player: i32, boat_oid: i32, exit: (i32, i32, i32)) {
    let iv = world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .copied();
    let near = maybe_position(world, player)
        .is_some_and(|p| dist3d_xyz(p.x, p.y, p.z, exit.0, exit.1, exit.2) <= 1000.0);
    let Some(iv) = iv.filter(|iv| {
        iv.boat_object_id == boat_oid
            && near
            && boat_state(world, boat_oid).is_some_and(|(_, _, _, moving)| !moving)
    }) else {
        send_to_player(world, player, sp::action_failed());
        return;
    };
    let heading = maybe_position(world, player).map_or(0, |p| p.heading);
    let stop = sp::stop_move_in_vehicle(player, boat_oid, iv.seat(), heading);
    broadcast::broadcast_including_self(world, player, &stop);
    world.objects.remove_component::<boat::InVehicle>(&player);
    send_to_player(world, player, sp::action_failed());
    let pkt = sp::get_off_vehicle(player, boat_oid, exit);
    broadcast::broadcast_including_self(world, player, &pkt);
    set_position(world, player, (exit.0, exit.1, exit.2));
    crate::game_loop::space::visibility::update_region(world, player);
    crate::game_loop::space::zones::revalidate_zone(world, player, true);
}

pub(crate) fn deck_walk_refused(world: &World, player: i32) -> bool {
    let bow_swing = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&player)
        .is_some_and(|a| a.attack_end_tick > world.tick)
        && crate::game_loop::combat::ranged::equipped_weapon_type(world, player)
            == Some(data::item_data::kinds::WeaponType::Bow);
    bow_swing
        || crate::game_loop::character::sit_stand::is_sitting(world, player)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, player)
        || crate::game_loop::helpers::is_alike_dead(world, player)
        || world
            .objects
            .get_component::<data::model::Player>(&player)
            .is_some_and(|p| p.teleporting)
}

/// `dest` and `origin` are relative to the boat; the world position stays the
/// boat's.
pub(crate) fn move_in_vehicle(
    world: &mut World,
    player: i32,
    boat_oid: i32,
    dest: (i32, i32, i32),
    origin: (i32, i32, i32),
) {
    let Some(iv) = world
        .objects
        .get_component::<boat::InVehicle>(&player)
        .copied()
    else {
        return;
    };
    if dest == origin {
        let heading = maybe_position(world, player).map_or(0, |p| p.heading);
        let stop = sp::stop_move_in_vehicle(player, boat_oid, iv.seat(), heading);
        send_to_player(world, player, stop);
        return;
    }
    if deck_walk_refused(world, player) {
        send_to_player(world, player, sp::action_failed());
        return;
    }
    let has_summon = crate::game_loop::servitor::pet_of(world, player).is_some()
        || crate::game_loop::servitor::first_servitor(world, player).is_some();
    if has_summon {
        send_sm_bare_to_player(
            world,
            player,
            sp::sm_ids::YOU_SHOULD_RELEASE_YOUR_PET_OR_SERVITOR_SO_THAT_IT_DOES_NOT_FALL_OFF_OF_THE_BOAT_AND_DROWN,
        );
        send_to_player(world, player, sp::action_failed());
        return;
    }
    let transformed = world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(|p| p.transform_id != 0);
    if transformed {
        send_sm_bare_to_player(
            world,
            player,
            sp::sm_ids::YOU_CANNOT_POLYMORPH_WHILE_RIDING_A_BOAT,
        );
        send_to_player(world, player, sp::action_failed());
        return;
    }
    // Only a rider of that boat may walk it: the packet must not re-seat
    // anyone, since boarding has its own checks.
    if iv.boat_object_id != boat_oid || boat_state(world, boat_oid).is_none() {
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<boat::InVehicle>(&player) {
        v.seat_x = dest.0;
        v.seat_y = dest.1;
        v.seat_z = dest.2;
    }
    let mov = sp::move_to_location_in_vehicle(player, boat_oid, dest, origin);
    broadcast::broadcast_including_self(world, player, &mov);
}

/// (x, y, z, moving).
fn boat_state(world: &World, boat_oid: i32) -> Option<(i32, i32, i32, bool)> {
    let moving = world.objects.get_component::<boat::Boat>(&boat_oid)?.moving;
    let p = world.objects.get_component::<Position>(&boat_oid)?;
    Some((p.x, p.y, p.z, moving))
}

/// (vehicle id, destination, origin), both positions relative to the vehicle.
pub(super) type DeckWalk = (i32, (i32, i32, i32), (i32, i32, i32));

pub(crate) fn handle_get_on_off_vehicle(
    world: &mut World,
    client_id: u32,
    body: &[u8],
    boarding: bool,
) {
    let Some((player, (boat_oid, at))) =
        player_and_fields::<(i32, (i32, i32, i32))>(world, client_id, body)
    else {
        return;
    };
    if boarding {
        board(world, player, boat_oid, at);
    } else {
        disembark(world, player, boat_oid, at);
    }
}

pub(crate) fn handle_move_in_vehicle(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (boat_oid, to, from))) =
        player_and_fields::<DeckWalk>(world, client_id, body)
    else {
        return;
    };
    if crate::game_loop::space::position::requests::refuse_move_after_talk(world, client_id, player)
    {
        return;
    }
    move_in_vehicle(world, player, boat_oid, to, from);
}
