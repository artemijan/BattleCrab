//! Riding a ferry: what boarding, walking the deck and stepping off answer,
//! how the ship moves with its riders, and what a harbor announces.

use super::*;

use crate::game_loop::space::{boats, shuttles};
use data::model::boat::{DockSchedule, DwellStage, Fare, InVehicle, RouteDef, VehiclePathPoint};
use data::zone_data::ZoneKind;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{opcodes, sm_ids};

const RIDER: i32 = 9601;

fn wp(x: i32, y: i32, dock: bool) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock,
        schedule: dock.then_some(0),
        starts_path: false,
    }
}

/// A dock's schedule of `stages`, free passage.
fn free_schedule(stages: Vec<DwellStage>) -> DockSchedule {
    DockSchedule {
        char_id: 801,
        fare: Fare {
            ticket_item_id: 0,
            oust: (0, 0, 0),
        },
        voyage: vec![],
        busy: None,
        sound: None,
        stages,
    }
}

fn spawn_ferry(
    world: &mut World,
    waypoints: Vec<VehiclePathPoint>,
    schedules: Vec<DockSchedule>,
) -> i32 {
    let route = world.boat_routes.register(RouteDef {
        waypoints,
        schedules,
    });
    boats::spawn_boat(world, route, 0)
}

/// A ferry anchored at (1000, 1000) for a long dwell, free passage.
fn anchored_ferry(world: &mut World) -> i32 {
    // The last stage weighs anchor at once: the first one holds the ferry at
    // the dock for ten minutes.
    let schedule = free_schedule(vec![
        DwellStage {
            messages: vec![7001],
            then_ms: 600_000,
        },
        DwellStage {
            messages: vec![],
            then_ms: 0,
        },
    ]);
    let waypoints = vec![wp(3000, 1000, false), wp(1000, 1000, true)];
    spawn_ferry(world, waypoints, vec![schedule])
}

fn opcodes_of(packets: &[Vec<u8>]) -> Vec<u8> {
    packets.iter().map(|p| p[0]).collect()
}

fn ints(p: &[u8], from: usize, n: usize) -> Vec<i32> {
    (0..n)
        .map(|i| {
            let at = from + 4 * i;
            i32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]])
        })
        .collect()
}

fn in_peace(world: &World, oid: i32) -> bool {
    crate::game_loop::space::zones::has_zone_flag(world, oid, ZoneKind::Peace)
}

/// [`RIDER`] at `(x, 1000)` and a ferry anchored at (1000, 1000).
fn by_the_ferry(x: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, x, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    drain(&mut rx);
    (world, rx, boat)
}

/// [`RIDER`] on the deck of an anchored ferry, at `seat`.
fn aboard(seat: (i32, i32, i32)) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut rx, boat) = by_the_ferry(1000);
    boats::board(&mut world, RIDER, boat, seat);
    drain(&mut rx);
    (world, rx, boat)
}

/// `RequestGetOnVehicle`'s `setInsideZone(ZoneId.PEACE, true)` and
/// `RequestGetOffVehicle`'s `false`: the deck is a peace zone for the ride.
#[test]
fn a_ferry_rider_is_in_a_peace_zone_until_they_step_off() {
    let (mut world, _rx, boat) = by_the_ferry(1000);
    assert!(!in_peace(&world, RIDER), "open ground before boarding");

    boats::board(&mut world, RIDER, boat, (20, 30, 0));
    assert!(in_peace(&world, RIDER), "the deck is a peace zone");

    boats::disembark(&mut world, RIDER, boat, (1100, 1000, -3600));
    assert!(world.objects.get_component::<InVehicle>(&RIDER).is_none());
    assert!(!in_peace(&world, RIDER), "ashore, the peace ends");
}

/// `setXYZ(boat.getX(), boat.getY(), boat.getZ())`: a rider stands where the
/// ferry is, whatever their seat; the seat is what the packets carry.
#[test]
fn a_rider_stands_where_the_ferry_is_not_at_the_seat() {
    let (mut world, mut rx, boat) = by_the_ferry(1100);

    boats::board(&mut world, RIDER, boat, (20, 30, 0));
    assert_eq!(at(&world, RIDER), (1000, 1000, -3600));
    let packets = drain(&mut rx);
    let get_on = packets
        .iter()
        .find(|p| p[0] == opcodes::GET_ON_VEHICLE)
        .expect("GetOnVehicle");
    assert_eq!(ints(get_on, 1, 5), vec![RIDER, boat, 20, 30, 0]);
}

/// Every refusal of `RequestGetOnVehicle` answers `ActionFailed`: too far,
/// or naming a ferry while aboard another. Re-boarding the same ferry
/// re-seats the rider.
#[test]
fn boarding_refusals_answer_action_failed_and_reboarding_reseats() {
    let (mut world, mut rx, boat) = by_the_ferry(2500);

    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    assert!(world.objects.get_component::<InVehicle>(&RIDER).is_none());
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    crate::game_loop::space::position::set_position(&mut world, RIDER, (1000, 1000, -3600));
    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    drain(&mut rx);
    boats::board(&mut world, RIDER, boat + 5000, (0, 0, 0));
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    boats::board(&mut world, RIDER, boat, (15, -5, 0));
    let iv = *world.comp::<InVehicle>(RIDER);
    assert_eq!((iv.seat_x, iv.seat_y), (15, -5), "re-seated");
    assert!(has_opcode(&drain(&mut rx), opcodes::GET_ON_VEHICLE));
}

/// `RequestGetOffVehicle`: a point beyond 1000 is refused; a good step off
/// sends `StopMoveInVehicle` (at the seat), `ActionFailed`, then
/// `GetOffVehicle`, in that order.
#[test]
fn stepping_off_checks_the_range_and_stops_on_deck_first() {
    let (mut world, mut rx, boat) = aboard((12, 34, 5));

    boats::disembark(&mut world, RIDER, boat, (3000, 1000, -3600));
    assert!(world.objects.get_component::<InVehicle>(&RIDER).is_some());
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    boats::disembark(&mut world, RIDER, boat, (1200, 1000, -3600));
    let step_off = [
        opcodes::STOP_MOVE_IN_VEHICLE,
        opcodes::ACTION_FAIL,
        opcodes::GET_OFF_VEHICLE,
    ];
    let mut packets = drain(&mut rx);
    packets.retain(|p| step_off.contains(&p[0]));
    assert_eq!(opcodes_of(&packets), step_off);
    assert_eq!(ints(&packets[0], 1, 5), vec![RIDER, boat, 12, 34, 5]);
    assert_eq!(pos(&world, RIDER), (1200, 1000));
}

/// `RequestMoveToLocationInVehicle`'s stop answers with the seat the server
/// holds (`getInVehiclePosition()`), not the client's point.
#[test]
fn a_stop_on_deck_reports_the_held_seat() {
    let (mut world, mut rx, boat) = aboard((7, 8, 0));

    boats::move_in_vehicle(&mut world, RIDER, boat, (90, 90, 0), (90, 90, 0));
    let packets = drain(&mut rx);
    assert_eq!(opcodes_of(&packets), vec![opcodes::STOP_MOVE_IN_VEHICLE]);
    assert_eq!(ints(&packets[0], 1, 5), vec![RIDER, boat, 7, 8, 0]);
}

/// A transformed rider may not walk the deck: "You cannot polymorph while
/// riding a boat." and `ActionFailed`; the seat stays.
#[test]
fn a_transformed_rider_cannot_walk_the_deck() {
    let (mut world, mut rx, boat) = aboard((0, 0, 0));
    world.player_mut(RIDER).transform_id = 105;

    boats::move_in_vehicle(&mut world, RIDER, boat, (50, 0, 0), (0, 0, 0));
    let packets = drain(&mut rx);
    assert_eq!(
        opcodes_of(&packets),
        vec![opcodes::SYSTEM_MESSAGE, opcodes::ACTION_FAIL]
    );
    assert_eq!(
        sm_id(&packets[0]),
        sm_ids::YOU_CANNOT_POLYMORPH_WHILE_RIDING_A_BOAT
    );
    let iv = *world.comp::<InVehicle>(RIDER);
    assert_eq!((iv.seat_x, iv.seat_y), (0, 0));
}

/// A rooted rider may not walk the deck (`isMovementDisabled()`); before
/// this round only an action block stopped them.
#[test]
fn a_rooted_rider_cannot_walk_the_deck() {
    let (mut world, mut rx, boat) = aboard((0, 0, 0));
    world
        .objects
        .add_components(&RIDER, data::model::components::combat::Immobilized);

    boats::move_in_vehicle(&mut world, RIDER, boat, (50, 0, 0), (0, 0, 0));
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);
}

/// `MoveToLocationInShuttle`: `isMovementDisabled()` refuses the walk, where
/// the port had only checked an action block.
#[test]
fn a_rooted_lift_rider_cannot_walk_about_the_lift() {
    const LIFT_RIDER: i32 = 3001;
    let (mut world, mut rx, lift) = super::shuttle_tests::beside_the_lift();

    let body = |ints: &[i32]| -> Vec<u8> { ints.iter().flat_map(|v| v.to_le_bytes()).collect() };
    send_ex(
        &mut world,
        1,
        exop::REQUEST_SHUTTLE_GET_ON,
        &body(&[LIFT_RIDER, 10, 10, 0]),
    );
    assert_eq!(shuttles::shuttle_of(&world, LIFT_RIDER), Some(lift));
    drain(&mut rx);
    world
        .objects
        .add_components(&LIFT_RIDER, data::model::components::combat::Immobilized);

    send_ex(
        &mut world,
        1,
        exop::MOVE_TO_LOCATION_IN_SHUTTLE,
        &body(&[lift, 60, 10, 0, 10, 10, 0]),
    );
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);
    let iv = *world.comp::<InVehicle>(LIFT_RIDER);
    assert_eq!((iv.seat_x, iv.seat_y), (10, 10), "the seat stays");
}

fn vehicle_started_states(packets: &[Vec<u8>], boat: i32) -> Vec<i32> {
    packets
        .iter()
        .filter(|p| {
            p[0] == opcodes::VEHICLE_START && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == boat
        })
        .map(|p| i32::from_le_bytes([p[5], p[6], p[7], p[8]]))
        .collect()
}

/// `BoatAI.moveTo`: where one of the script's paths begins the stopped
/// ferry announces `VehicleStarted(1)`; between the points of a path it
/// does not.
#[test]
fn a_ferry_announces_vehicle_started_where_a_path_begins() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 9505, 1000, 1000, -3600);
    drain(&mut rx);
    let waypoints = vec![
        VehiclePathPoint {
            starts_path: true,
            ..wp(1200, 1000, false)
        },
        wp(1400, 1000, false),
        wp(1000, 1000, false),
    ];
    // Spawned mid-route (the last point is no dock): it sails for point 0.
    let boat = spawn_ferry(&mut world, waypoints, vec![]);
    assert_eq!(vehicle_started_states(&drain(&mut rx), boat), vec![1]);
    // Point 0 → 1 continues the same path.
    advance_ticks(&mut world, 25);
    commons::assert_empty!(vehicle_started_states(&drain(&mut rx), boat));
}

/// `Vehicle.updatePosition`: a ferry under way and its riders move along
/// the leg between waypoints, and a rider's region follows the ship.
#[test]
fn a_ferry_and_its_rider_move_along_the_leg() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let waypoints = vec![wp(9000, 1000, false), wp(1000, 1000, false)];
    let boat = spawn_ferry(&mut world, waypoints, vec![]);
    let _rx = ingame_player(&mut world, 1, 9506, 1000, 1000, -3600);
    world.objects.add_components(
        &9506,
        InVehicle {
            boat_object_id: boat,
            seat_x: 0,
            seat_y: 0,
            seat_z: 0,
        },
    );
    // 8000 units at 200/s: 40 s. Halfway, both are near x 5000.
    advance_ticks(&mut world, 200);
    let bx = world.position(boat).x;
    let px = world.position(9506).x;
    let pz = world.position(9506).z;
    assert!((4800..=5200).contains(&bx), "the ferry is mid-leg at {bx}");
    assert_eq!(px, bx, "the rider is where the ferry is");
    assert_eq!(
        world
            .comp::<data::model::components::space::RegionCell>(9506)
            .0,
        data::model::region::region_of(px, 1000, pz),
        "the rider's region went with the ship"
    );
}

/// The ferry faces its next waypoint by `calculateHeadingFrom` (+360°,
/// × 182.044444444, truncated): due south of east by a hair is 65535, not 0.
#[test]
fn a_ferry_faces_by_javas_heading_formula() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let waypoints = vec![wp(100_000, 999, false), wp(1000, 1000, false)];
    let boat = spawn_ferry(&mut world, waypoints, vec![]);
    let heading = world.position(boat).heading;
    assert_eq!(
        heading,
        data::model::movement::calculate_heading(99_000.0, -1.0)
    );
    assert_eq!(heading, 65535);
}

/// `BoatManager.broadcastPacketsToPlayers`: a harbor's announcements reach
/// everyone within `BoatBroadcastRadius` (20,000) of either harbor, not only
/// the regions next to it.
#[test]
fn ferry_announcements_reach_the_broadcast_radius() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut near = ingame_player(&mut world, 41, 0x1000_0041, 13_000, 1000, -3600);
    let mut far = ingame_player(&mut world, 42, 0x1000_0043, 31_000, 1000, -3600);
    let schedule = free_schedule(vec![DwellStage {
        messages: vec![7001],
        then_ms: 60_000,
    }]);
    let harbors = vec![wp(-5000, 1000, true), wp(1000, 1000, true)];
    spawn_ferry(&mut world, harbors, vec![schedule]);
    // The npc string of a `Say2`.
    let announced = |packets: &[Vec<u8>]| {
        packets
            .iter()
            .any(|p| p.len() >= 17 && p[0] == opcodes::SAY2 && ints(p, 13, 1) == [7001])
    };
    assert!(announced(&drain(&mut near)), "12,000 from the harbor");
    assert!(
        !announced(&drain(&mut far)),
        "30,000 from the one, 36,000 from the other"
    );
}

/// The ferries of a server that just booted, and player 100 on the Gludin dock:
/// what they were sent since.
pub(super) fn on_the_gludin_dock_at_boot() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.general.allow_boat = true;
    let mut rx = ingame_player(&mut world, 1, 100, -95_686, 150_700, -3610);
    drain(&mut rx);
    boats::spawn_boats(&mut world);
    (world, rx)
}

/// `getNewBoat(..., heading)`: a ferry is put at its dock facing the harbor's
/// way, and whoever stands there is shown it so (they all used to face 0,
/// east, until they first sailed).
#[test]
fn a_ferry_is_shown_facing_its_harbors_way() {
    let (world, mut rx) = on_the_gludin_dock_at_boot();

    let shown: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == opcodes::VEHICLE_INFO)
        .collect();
    assert_eq!(shown.len(), 1, "the one ferry of this dock");
    // Object id, x, y, z, heading.
    let info = ints(&shown[0], 1, 5);
    let (oid, heading) = (info[0], info[4]);
    assert_ne!(heading, 0);
    assert_eq!(world.comp::<data::model::boat::Boat>(oid).heading, heading);
    assert_eq!(world.position(oid).heading, heading);
}
