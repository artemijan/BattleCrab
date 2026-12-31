use super::*;
use crate::game_loop::space::boats;

use data::model::boat::{
    Boat, DockSchedule, DwellStage, Fare, InVehicle, RouteDef, RouteId, VehiclePathPoint,
};

fn boat_announced(packets: &[Vec<u8>], msg_id: u32) -> bool {
    packets.iter().any(|p| {
        p.len() >= 17
            && p[0] == server_packets::opcodes::SAY2
            && i32::from_le_bytes([p[5], p[6], p[7], p[8]])
                == data::enums::ChatType::Boat.client_id()
            && i32::from_le_bytes([p[13], p[14], p[15], p[16]]) == msg_id.cast_signed()
    })
}

pub(crate) fn wp(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock: false,
        schedule: None,
        starts_path: false,
    }
}

pub(crate) fn dock(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        dock: true,
        schedule: Some(0),
        ..wp(x, y)
    }
}

fn ids_deleted(packets: &[Vec<u8>]) -> Vec<i32> {
    i32s_at(packets, server_packets::opcodes::DELETE_OBJECT, 1)
}

fn spawn_on(world: &mut World, def: RouteDef) -> i32 {
    let route = world.boat_routes.register(def);
    boats::spawn_boat(world, route, 0)
}

fn free_fare() -> Fare {
    Fare {
        ticket_item_id: 0,
        oust: (0, 0, 0),
    }
}

fn test_route() -> RouteDef {
    RouteDef {
        waypoints: vec![wp(1200, 1000), wp(1400, 1000), wp(1600, 1000)],
        schedules: vec![],
    }
}

#[test]
fn ferry_cycles_through_its_waypoints() {
    let (mut world, _tx, _db, _l) = test_world();
    let boat = spawn_on(&mut world, test_route());

    assert_eq!(
        pos(&world, boat),
        (1600, 1000),
        "starts at the dock (last waypoint)"
    );

    for (leg, ticks, x) in [
        // 400 units at speed 200 is about 2 s, or 20 ticks.
        ("arrived at waypoint 0", 21, 1200),
        ("→ waypoint 1", 11, 1400),
        ("→ waypoint 2", 11, 1600),
        ("loops back to waypoint 0", 21, 1200),
    ] {
        advance_ticks(&mut world, ticks);
        assert_eq!(pos(&world, boat), (x, 1000), "{leg}");
    }
}

#[test]
fn every_ferry_starts_docked_and_every_harbor_announces_its_own_departure() {
    let (mut world, _tx, _db, _l) = test_world();
    boats::spawn_boats(&mut world);

    let mut routes: Vec<RouteId> = Vec::new();
    world.objects.for_each_mut::<&Boat>(|boat| {
        assert!(!boat.moving, "ferry starts anchored at a dock");
        routes.push(boat.route);
    });
    assert!(!routes.is_empty(), "the ferries spawn");

    for id in routes {
        let def = world.boat_routes.get(id);
        assert!(
            def.waypoints.last().unwrap().dock,
            "every route ends at a dock (the ferry spawns anchored there)"
        );
        let mut departures = Vec::new();
        for dock_wp in def.waypoints.iter().filter(|p| p.dock) {
            let sched = def
                .schedule_of(dock_wp)
                .expect("every ferry dock has an announcement schedule");
            assert!(
                sched.stages.len() >= 2,
                "a dwell has an arrival stage and a departure stage"
            );
            assert!(
                sched.stages.iter().all(|s| !s.messages.is_empty()),
                "every dwell stage announces something"
            );
            let last = sched.stages.last().unwrap();
            assert_eq!(
                last.then_ms, 0,
                "the final stage departs immediately after its shout"
            );
            assert!(
                !departures.contains(&&last.messages),
                "two harbors announce the same departure: {:?}",
                last.messages
            );
            departures.push(&last.messages);
        }
    }
}

fn dock_sched(stages: &[(&[u32], u64)]) -> DockSchedule {
    let stage = |&(messages, then_ms): &(&[u32], u64)| DwellStage {
        messages: messages.to_vec(),
        then_ms,
    };
    DockSchedule {
        char_id: 801,
        fare: free_fare(),
        voyage: vec![],
        busy: None,
        sound: None,
        stages: stages.iter().map(stage).collect(),
    }
}

fn test_dock_sched() -> DockSchedule {
    dock_sched(&[(&[7001, 7002], 500), (&[7003], 300), (&[7004], 0)])
}

fn route(sched: DockSchedule) -> RouteDef {
    RouteDef {
        waypoints: vec![wp(1200, 1000), dock(1000, 1000)],
        schedules: vec![sched],
    }
}

fn waiting_at_the_harbor() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = test_world();
    let rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    let boat = spawn_on(&mut world, route(test_dock_sched()));
    (world, rx, boat)
}

#[test]
fn dock_dwell_announces_each_stage_then_departs() {
    let (mut world, mut rx, boat) = waiting_at_the_harbor();

    let moving = |w: &World| w.comp::<Boat>(boat).moving;

    assert!(!moving(&world), "anchored on arrival");
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7001), "arrival announcement broadcast");
    assert!(boat_announced(&p, 7002), "second arrival line broadcast");
    assert!(!boat_announced(&p, 7003), "later stages have not fired yet");

    advance_ticks(&mut world, 6);
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7003), "\"leaving soon\" stage broadcast");
    assert!(!moving(&world), "still anchored between stages");

    advance_ticks(&mut world, 4);
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7004), "\"leaving now\" stage broadcast");
    assert!(moving(&world), "ferry set sail after the last stage");
    assert_eq!(
        world.comp::<Boat>(boat).leg,
        0,
        "departed toward the next leg (index 0)"
    );
}

const BOAT_TICKET: i32 = 1074;

fn fare_dock_sched() -> DockSchedule {
    DockSchedule {
        fare: Fare {
            ticket_item_id: BOAT_TICKET,
            oust: (900, 900, -3600),
        },
        ..dock_sched(&[(&[7001], 300), (&[7002], 0)])
    }
}

#[test]
fn departing_ferry_collects_tickets_and_ousts_stowaways() {
    let (mut world, _tx, _db, _l) = test_world();
    let _rx_payer = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    let _rx_stow = ingame_player(&mut world, 2, 200, 1000, 1000, -3600);
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&100)
            .unwrap()
            .add_item(&data.item_data, 9_000_100, BOAT_TICKET, 1);
    }
    let boat = spawn_on(&mut world, route(fare_dock_sched()));
    boats::board(&mut world, 100, boat, (0, 0, 0));
    boats::board(&mut world, 200, boat, (0, 0, 0));
    assert!(world.objects.get_component::<InVehicle>(&100).is_some());
    assert!(world.objects.get_component::<InVehicle>(&200).is_some());

    advance_ticks(&mut world, 5);
    assert!(world.comp::<Boat>(boat).moving, "ferry departed");

    assert!(
        world.objects.get_component::<InVehicle>(&100).is_some(),
        "paying passenger rode on"
    );
    let tickets_left = world.bag(100).count_of(BOAT_TICKET);
    assert_eq!(tickets_left, 0, "the ticket was collected");

    assert!(
        world.objects.get_component::<InVehicle>(&200).is_none(),
        "stowaway removed from the boat"
    );
    let pos = world.position(200);
    assert_eq!((pos.x, pos.y), (900, 900), "stowaway teleported ashore");
}

#[test]
fn walking_on_deck_moves_the_seat_and_broadcasts() {
    use network::server_packets::opcodes;
    let (mut world, mut rx, boat) = waiting_at_the_harbor();
    boats::board(&mut world, 100, boat, (0, 0, 0));
    let _ = drain(&mut rx);

    boats::move_in_vehicle(&mut world, 100, boat, (50, -20, 0), (0, 0, 0));
    let iv = world.comp::<InVehicle>(100);
    assert_eq!(
        (iv.seat_x, iv.seat_y, iv.seat_z),
        (50, -20, 0),
        "the rider's seat moved to the new deck spot"
    );
    // A deck walk moves only the seat; the world position stays the boat's.
    let pos = world.position(100);
    assert_eq!(
        (pos.x, pos.y),
        (1000, 1000),
        "rider stands where the boat is"
    );
    let p = drain(&mut rx);
    assert!(
        has_opcode(&p, opcodes::MOVE_TO_LOCATION_IN_VEHICLE),
        "the on-deck walk is broadcast"
    );

    // A zero-length move is a stop request and leaves the seat unchanged.
    boats::move_in_vehicle(&mut world, 100, boat, (50, -20, 0), (50, -20, 0));
    let iv = world.comp::<InVehicle>(100);
    assert_eq!(
        (iv.seat_x, iv.seat_y),
        (50, -20),
        "stop leaves the seat put"
    );
    let p = drain(&mut rx);
    assert!(
        has_opcode(&p, opcodes::STOP_MOVE_IN_VEHICLE),
        "a no-op move stops the rider"
    );
    assert!(
        !has_opcode(&p, opcodes::MOVE_TO_LOCATION_IN_VEHICLE),
        "a stop does not broadcast a walk"
    );
}

fn voyage_dock_sched() -> DockSchedule {
    DockSchedule {
        voyage: vec![(200, vec![8001])],
        ..dock_sched(&[(&[7001], 100), (&[7002], 0)])
    }
}

fn voyage_route() -> RouteDef {
    RouteDef {
        waypoints: vec![wp(3000, 1000), dock(1000, 1000)],
        schedules: vec![voyage_dock_sched()],
    }
}

#[test]
fn in_transit_arrival_shout_fires_while_sailing_then_stops_once_docked() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);

    let boat = spawn_on(&mut world, voyage_route());
    let _ = drain(&mut rx);
    advance_ticks(&mut world, 2);
    assert!(world.comp::<Boat>(boat).moving, "ferry is sailing");

    advance_ticks(&mut world, 3);
    let p = drain(&mut rx);
    assert!(
        boat_announced(&p, 8001),
        "the in-transit arrival shout was broadcast"
    );

    if let Some(b) = world.objects.get_component_mut::<Boat>(&boat) {
        b.moving = false;
    }
    boats::handle_voyage_shout(&mut world, boat, 0, 0);
    let p = drain(&mut rx);
    assert!(
        !boat_announced(&p, 8001),
        "no in-transit shout once the ferry has docked"
    );
}

/// The packet's boat id is checked against the boat actually boarded, so a
/// forged packet cannot re-seat the rider onto another ship.
#[test]
fn a_stop_on_deck_moves_the_seat_on_the_riders_own_boat_only() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    let boat = spawn_on(&mut world, route(fare_dock_sched()));
    let other = spawn_on(&mut world, test_route());
    boats::board(&mut world, 100, boat, (7, 7, 0));
    let heading = world.position(100).heading;
    drain(&mut rx);

    for (label, id, seat, heading, told) in [
        ("another boat", other, (7, 7, 0), heading, false),
        ("their own", boat, (40, -15, 0), 12345, true),
    ] {
        let mut body = Vec::new();
        for v in [id, 40, -15, 0, 12345] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        send(&mut world, 1, cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE, body);

        let iv = world.comp::<InVehicle>(100);
        assert_eq!((iv.seat_x, iv.seat_y, iv.seat_z), seat, "{label}: seat");
        assert_eq!(world.position(100).heading, heading, "{label}: heading");
        let sent = drain(&mut rx);
        assert_eq!(
            has_opcode(&sent, server_packets::opcodes::STOP_MOVE_IN_VEHICLE),
            told,
            "{label}: the stop is broadcast, the mover included"
        );
        assert!(told || sent.is_empty(), "{label}: nothing is broadcast");
    }
}

#[test]
fn a_ferry_is_shown_to_a_player_who_comes_into_range() {
    let (mut world, _tx, _db, _l) = test_world();
    let boat = spawn_on(&mut world, test_route());
    let (bx, by) = pos(&world, boat);
    let mut rx = ingame_player(&mut world, 1, 100, bx + 200_000, by, -3600);
    drain(&mut rx);

    set_position(&mut world, 100, (bx + 100, by, -3600));
    visibility::update_region(&mut world, 100);
    let seen = drain(&mut rx);
    assert!(
        seen.iter()
            .any(|p| p[0] == server_packets::opcodes::VEHICLE_INFO
                && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == boat),
        "VehicleInfo on coming into range"
    );

    set_position(&mut world, 100, (bx + 200_000, by, -3600));
    visibility::update_region(&mut world, 100);
    assert!(
        ids_deleted(&drain(&mut rx)).contains(&boat),
        "DeleteObject on leaving"
    );
}

#[test]
fn a_ferry_sailing_out_of_view_is_removed() {
    let (mut world, _tx, _db, _l) = test_world();
    let far = 30_000;
    let route = RouteDef {
        waypoints: vec![wp(far, 1000), dock(1000, 1000)],
        schedules: vec![test_dock_sched()],
    };
    let boat = spawn_on(&mut world, route);
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    drain(&mut rx);
    for _ in 0..20_000 {
        advance_ticks(&mut world, 1);
        let at = world.position(boat).x;
        if at == far {
            break;
        }
    }
    assert!(
        ids_deleted(&drain(&mut rx)).contains(&boat),
        "the departed ferry is deleted for the player left on the dock"
    );
}
