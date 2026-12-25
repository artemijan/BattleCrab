//! Round 16 parity audit: vehicles, mini-games and events packets
//! (`docs/salvation/parity-audit-2026-12-24-round16-vehicle-minigame-packets.md`).

use super::*;

use crate::data::DIST_GAME;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::space::{boats, shuttles};
use crate::model::boat::{DockSchedule, DwellStage, Fare, InVehicle, RouteDef, VehiclePathPoint};
use crate::model::components::space::Position;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const RIDER: i32 = 9601;

fn wp(x: i32, dock: bool) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y: 1000,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock,
        schedule: dock.then_some(0),
        starts_path: false,
    }
}

/// A ferry anchored at (1000, 1000) for a long dwell, free passage.
fn anchored_ferry(world: &mut World) -> i32 {
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![wp(3000, false), wp(1000, true)],
        schedules: vec![DockSchedule {
            char_id: 801,
            fare: Fare {
                ticket_item_id: 0,
                oust_x: 0,
                oust_y: 0,
                oust_z: 0,
            },
            voyage: vec![],
            busy: None,
            sound: None,
            // The last stage weighs anchor at once: the first one holds the
            // ferry at the dock for ten minutes.
            stages: vec![
                DwellStage {
                    messages: vec![7001],
                    then_ms: 600_000,
                },
                DwellStage {
                    messages: vec![],
                    then_ms: 0,
                },
            ],
        }],
    });
    boats::spawn_boat(world, route, 0)
}

fn opcodes_of(packets: &[Vec<u8>]) -> Vec<u8> {
    packets.iter().map(|p| p[0]).collect()
}

fn sm_id(p: &[u8]) -> i16 {
    i16::from_le_bytes([p[1], p[2]])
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

/// `RequestGetOnVehicle`'s `setInsideZone(ZoneId.PEACE, true)` and
/// `RequestGetOffVehicle`'s `false`: the deck is a peace zone for the ride.
#[test]
fn a_ferry_rider_is_in_a_peace_zone_until_they_step_off() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, RIDER, 1000, 1000, -3600);
    let boat = anchored_ferry(&mut world);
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
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 1100, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    drain(&mut rx);

    boats::board(&mut world, RIDER, boat, (20, 30, 0));
    let p = *world.objects.get_component::<Position>(&RIDER).unwrap();
    assert_eq!((p.x, p.y, p.z), (1000, 1000, -3600));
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
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 2500, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    drain(&mut rx);

    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    assert!(world.objects.get_component::<InVehicle>(&RIDER).is_none());
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    crate::game_loop::space::position::set_position(&mut world, RIDER, (1000, 1000, -3600));
    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    drain(&mut rx);
    boats::board(&mut world, RIDER, boat + 5000, (0, 0, 0));
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    boats::board(&mut world, RIDER, boat, (15, -5, 0));
    let iv = *world.objects.get_component::<InVehicle>(&RIDER).unwrap();
    assert_eq!((iv.seat_x, iv.seat_y), (15, -5), "re-seated");
    assert!(has_opcode(&drain(&mut rx), opcodes::GET_ON_VEHICLE));
}

/// `RequestGetOffVehicle`: a point beyond 1000 is refused; a good step off
/// sends `StopMoveInVehicle` (at the seat), `ActionFailed`, then
/// `GetOffVehicle`, in that order.
#[test]
fn stepping_off_checks_the_range_and_stops_on_deck_first() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 1000, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    boats::board(&mut world, RIDER, boat, (12, 34, 5));
    drain(&mut rx);

    boats::disembark(&mut world, RIDER, boat, (3000, 1000, -3600));
    assert!(world.objects.get_component::<InVehicle>(&RIDER).is_some());
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);

    boats::disembark(&mut world, RIDER, boat, (1200, 1000, -3600));
    let packets: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| {
            [
                opcodes::STOP_MOVE_IN_VEHICLE,
                opcodes::ACTION_FAIL,
                opcodes::GET_OFF_VEHICLE,
            ]
            .contains(&p[0])
        })
        .collect();
    assert_eq!(
        opcodes_of(&packets),
        vec![
            opcodes::STOP_MOVE_IN_VEHICLE,
            opcodes::ACTION_FAIL,
            opcodes::GET_OFF_VEHICLE
        ]
    );
    assert_eq!(ints(&packets[0], 1, 5), vec![RIDER, boat, 12, 34, 5]);
    let p = *world.objects.get_component::<Position>(&RIDER).unwrap();
    assert_eq!((p.x, p.y), (1200, 1000));
}

/// `RequestMoveToLocationInVehicle`'s stop answers with the seat the server
/// holds (`getInVehiclePosition()`), not the client's point.
#[test]
fn a_stop_on_deck_reports_the_held_seat() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 1000, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    boats::board(&mut world, RIDER, boat, (7, 8, 0));
    drain(&mut rx);

    boats::move_in_vehicle(&mut world, RIDER, boat, (90, 90, 0), (90, 90, 0));
    let packets = drain(&mut rx);
    assert_eq!(opcodes_of(&packets), vec![opcodes::STOP_MOVE_IN_VEHICLE]);
    assert_eq!(ints(&packets[0], 1, 5), vec![RIDER, boat, 7, 8, 0]);
}

/// A transformed rider may not walk the deck: "You cannot polymorph while
/// riding a boat." and `ActionFailed`; the seat stays.
#[test]
fn a_transformed_rider_cannot_walk_the_deck() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 1000, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    drain(&mut rx);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&RIDER)
        .unwrap()
        .transform_id = 105;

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
    let iv = *world.objects.get_component::<InVehicle>(&RIDER).unwrap();
    assert_eq!((iv.seat_x, iv.seat_y), (0, 0));
}

/// A rooted rider may not walk the deck (`isMovementDisabled()`); before
/// this round only an action block stopped them.
#[test]
fn a_rooted_rider_cannot_walk_the_deck() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, RIDER, 1000, 1000, -3600);
    let boat = anchored_ferry(&mut world);
    boats::board(&mut world, RIDER, boat, (0, 0, 0));
    drain(&mut rx);
    world
        .objects
        .add_components(&RIDER, crate::model::components::combat::Immobilized);

    boats::move_in_vehicle(&mut world, RIDER, boat, (50, 0, 0), (0, 0, 0));
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);
}

/// `MoveToLocationInShuttle`: `isMovementDisabled()` refuses the walk, where
/// the port had only checked an action block.
#[test]
fn a_rooted_lift_rider_cannot_walk_about_the_lift() {
    const LIFT_RIDER: i32 = 3001;
    const CRUMA: (i32, i32, i32) = (17728, 114176, -3502);
    let (mut world, ..) = combat_test_world();
    world.data.shuttles = crate::data::shuttle_data::ShuttleData::load_from(DIST_GAME).into();
    let doors = crate::data::DoorData::load_from(DIST_GAME);
    for id in [20210004, 20210005] {
        let t = doors.get(id).unwrap().clone();
        let (low, high) = (t.z_min(), t.z_max());
        std::sync::Arc::get_mut(&mut world.geo)
            .unwrap()
            .doors
            .register(id, t.node_x, t.node_y, low, high, t.open_by_default);
        world.data.door_data.insert_for_test(t);
    }
    crate::game_loop::npc::doors::spawn_doors(&mut world);
    let mut rx = ingame_caster(&mut world, 1, LIFT_RIDER, CRUMA.0 - 200, CRUMA.1);
    crate::game_loop::space::position::set_position(
        &mut world,
        LIFT_RIDER,
        (CRUMA.0 - 200, CRUMA.1, -3440),
    );
    shuttles::spawn_all(&mut world);
    let lift = *world.shuttles.last().unwrap();

    let ex = |op: u16, ints: &[i32]| {
        let mut w = PacketWriter::new();
        w.write_u8(cop::EX_PACKET);
        w.write_i16(op as i16);
        for &v in ints {
            w.write_i32(v);
        }
        w.into_bytes()
    };
    on_packet(
        &mut world,
        1,
        ex(exop::REQUEST_SHUTTLE_GET_ON, &[LIFT_RIDER, 10, 10, 0]),
    );
    assert_eq!(shuttles::shuttle_of(&world, LIFT_RIDER), Some(lift));
    drain(&mut rx);
    world
        .objects
        .add_components(&LIFT_RIDER, crate::model::components::combat::Immobilized);

    on_packet(
        &mut world,
        1,
        ex(
            exop::MOVE_TO_LOCATION_IN_SHUTTLE,
            &[lift, 60, 10, 0, 10, 10, 0],
        ),
    );
    assert_eq!(opcodes_of(&drain(&mut rx)), vec![opcodes::ACTION_FAIL]);
    let iv = *world
        .objects
        .get_component::<InVehicle>(&LIFT_RIDER)
        .unwrap();
    assert_eq!((iv.seat_x, iv.seat_y), (10, 10), "the seat stays");
}
