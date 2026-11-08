//! The shuttles: `ShuttleData`'s spawn, `ShuttleEngine`'s cycle and the
//! four `clientpackets/shuttle` requests.

use super::*;
use crate::game_loop::space::shuttles;
use crate::model::boat::InVehicle;
use crate::model::components::space::Position;
use crate::model::shuttle::Shuttle;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

/// Magmeld 1's spawn point.
const AT: (i32, i32, i32) = (206580, 82700, -1035);

/// A world with the dist's shuttles spawned, returning Magmeld 1's id.
fn shuttle_world() -> (World, i32) {
    let (mut world, _tx, _db, _l) = test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    shuttles::spawn_at_boot(&mut world);
    let first = world.shuttles[0];
    (world, first)
}

fn shuttle(world: &World, id: i32) -> &Shuttle {
    world.objects.get_component::<Shuttle>(&id).unwrap()
}

fn stops_open(world: &World, id: i32) -> Vec<bool> {
    shuttle(world, id).stops.iter().map(|s| s.open).collect()
}

fn body(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect()
}

fn seat(world: &World, player: i32) -> Option<(i32, i32, i32)> {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .map(|iv| (iv.seat_x, iv.seat_y, iv.seat_z))
}

/// **The three shuttles spawn at their data points, stops open.** The
/// engine first runs a second later: stop 0 open, stop 1 closed, 15 s on;
/// then everything closed for 1 s; then the ride up, which takes the
/// 1358 vertical units at speed 350 (3.88 s) and runs the engine again 10
/// ms after: stop 1 opens.
#[test]
fn the_engine_cycles_the_doors_and_rides_up() {
    let (mut world, id) = shuttle_world();
    assert_eq!(world.shuttles.len(), 3);
    let p = world.objects.get_component::<Position>(&id).unwrap();
    assert_eq!((p.x, p.y, p.z), AT);
    assert_eq!(stops_open(&world, id), [true, true]);
    assert_eq!(shuttle(&world, id).move_speed, 300);

    advance_ticks(&mut world, 10);
    assert_eq!(stops_open(&world, id), [true, false]);
    assert_eq!(shuttle(&world, id).cycle, 1);
    advance_ticks(&mut world, 150);
    assert_eq!(stops_open(&world, id), [false, false]);
    advance_ticks(&mut world, 10);
    let s = shuttle(&world, id);
    assert_eq!(s.cycle, 3);
    assert_eq!((s.move_speed, s.rotation_speed), (350, 4000));
    assert_eq!(s.leg.unwrap().to, (206580, 82700, 323));

    advance_ticks(&mut world, 38);
    assert_eq!(
        world.objects.get_component::<Position>(&id).unwrap().z,
        -1035
    );
    advance_ticks(&mut world, 1);
    assert_eq!(world.objects.get_component::<Position>(&id).unwrap().z, 323);
    assert_eq!(stops_open(&world, id), [false, false]);
    advance_ticks(&mut world, 1);
    assert_eq!(stops_open(&world, id), [false, true]);
    assert_eq!(shuttle(&world, id).cycle, 4);
}

/// **Getting on takes the shuttle in range and the client's seat.** The
/// broadcast carries the seat, the rider stands at the shuttle, and their
/// UserInfo names it. A second request only moves the seat.
#[test]
fn getting_on_seats_the_rider_on_the_shuttle() {
    let (mut world, id) = shuttle_world();
    let mut rx = ingame_player(&mut world, 1, 100, AT.0 + 300, AT.1, AT.2);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 10, 20, 30])),
    );
    assert_eq!(seat(&world, 100), Some((10, 20, 30)));
    assert_eq!(shuttles::shuttle_of(&world, 100), Some(id));
    let p = world.objects.get_component::<Position>(&100).unwrap();
    assert_eq!((p.x, p.y, p.z), AT);
    let pkts = drain(&mut rx);
    let on = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_GETON_SHUTTLE))
        .expect("ExShuttleGetOn");
    assert_eq!(ints(on), [100, id, 10, 20, 30]);
    let view = crate::model::PlayerView::of(&world.objects, 100).unwrap();
    assert_eq!(view.vehicle.map(|v| v.boat_object_id), Some(id));

    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 1, 2, 3])),
    );
    assert_eq!(seat(&world, 100), Some((1, 2, 3)));
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_GETON_SHUTTLE))
    );
}

/// **A player 1000 or more away boards nothing.**
#[test]
fn a_far_player_does_not_board() {
    let (mut world, _) = shuttle_world();
    let _rx = ingame_player(&mut world, 1, 100, AT.0 + 1000, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    assert!(seat(&world, 100).is_none());
}

/// **Getting off sets the rider where the client says.**
#[test]
fn getting_off_steps_off_at_the_client_point() {
    let (mut world, id) = shuttle_world();
    let mut rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_GETOFF_SHUTTLE,
            &body(&[100, AT.0 + 50, AT.1, AT.2]),
        ),
    );
    assert!(seat(&world, 100).is_none());
    let p = world.objects.get_component::<Position>(&100).unwrap();
    assert_eq!((p.x, p.y, p.z), (AT.0 + 50, AT.1, AT.2));
    let pkts = drain(&mut rx);
    let off = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_GETOFF_SHUTTLE))
        .expect("ExShuttleGetOff");
    assert_eq!(ints(off), [100, id, AT.0 + 50, AT.1, AT.2]);
}

/// **A walk in the shuttle moves the seat and is broadcast; a zero walk
/// answers the stop with the packet's boat id.** Off a shuttle a zero walk
/// sends nothing.
#[test]
fn a_walk_in_the_shuttle_moves_the_seat() {
    let (mut world, id) = shuttle_world();
    let mut rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_MOVE_TO_LOCATION_IN_SHUTTLE,
            &body(&[id, 5, 5, 5, 5, 5, 5]),
        ),
    );
    assert!(drain(&mut rx).is_empty());

    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_MOVE_TO_LOCATION_IN_SHUTTLE,
            &body(&[id, 40, 50, 0, 0, 0, 0]),
        ),
    );
    assert_eq!(seat(&world, 100), Some((40, 50, 0)));
    let pkts = drain(&mut rx);
    let walk = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MOVE_TO_LOCATION_IN_SHUTTLE))
        .expect("ExMoveToLocationInShuttle");
    assert_eq!(ints(walk), [100, id, 40, 50, 0, 0, 0, 0]);

    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_MOVE_TO_LOCATION_IN_SHUTTLE,
            &body(&[777, 1, 1, 1, 1, 1, 1]),
        ),
    );
    let pkts = drain(&mut rx);
    let stop = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_STOP_MOVE_LOCATION_IN_SHUTTLE))
        .expect("ExStopMoveInShuttle");
    assert_eq!(ints(stop)[..5], [100, 777, 40, 50, 0]);
}

/// **A stop report re-seats only a rider of that shuttle.**
#[test]
fn a_stop_report_needs_the_riders_shuttle() {
    let (mut world, id) = shuttle_world();
    let mut rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_CAN_NOT_MOVE_ANYMORE_IN_SHUTTLE,
            &body(&[id + 1, 9, 9, 9, 100]),
        ),
    );
    assert_eq!(seat(&world, 100), Some((0, 0, 0)));
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_CAN_NOT_MOVE_ANYMORE_IN_SHUTTLE,
            &body(&[id, 9, 9, 9, 100]),
        ),
    );
    assert_eq!(seat(&world, 100), Some((9, 9, 9)));
    assert_eq!(
        world
            .objects
            .get_component::<Position>(&100)
            .unwrap()
            .heading,
        100
    );
    let pkts = drain(&mut rx);
    let stop = pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_STOP_MOVE_LOCATION_IN_SHUTTLE))
        .expect("ExStopMoveInShuttle");
    assert_eq!(ints(stop), [100, id, 9, 9, 9, 100]);
}

/// **A rider arrives with the shuttle.**
#[test]
fn a_rider_rides_up_with_the_shuttle() {
    let (mut world, id) = shuttle_world();
    let _rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    advance_ticks(&mut world, 10 + 150 + 10 + 39);
    assert_eq!(world.objects.get_component::<Position>(&id).unwrap().z, 323);
    assert_eq!(
        world.objects.get_component::<Position>(&100).unwrap().z,
        323
    );
}

/// **`//reload shuttle` lets the riders go and spawns the shuttles again;
/// the old engine stops with its shuttle.**
#[test]
fn reload_respawns_the_shuttles() {
    let (mut world, old) = shuttle_world();
    let _rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    shuttles::reload(&mut world);
    assert_eq!(world.shuttles.len(), 3);
    assert!(!world.objects.contains_id(&old));
    assert!(seat(&world, 100).is_none());
    let new = world.shuttles[0];
    advance_ticks(&mut world, 10);
    assert_eq!(stops_open(&world, new), [true, false]);
    assert_eq!(shuttle(&world, new).cycle, 1);
}

/// **A teleport takes the rider off.**
#[test]
fn a_teleport_leaves_the_shuttle() {
    let (mut world, _) = shuttle_world();
    let _rx = ingame_player(&mut world, 1, 100, AT.0, AT.1, AT.2);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_GETON_SHUTTLE, &body(&[100, 0, 0, 0])),
    );
    crate::game_loop::death::teleport_player(&mut world, 100, 0, 0, 0);
    assert!(seat(&world, 100).is_none());
}
