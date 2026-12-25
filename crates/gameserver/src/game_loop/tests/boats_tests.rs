//! Boat ferry engine (G24.5): a ferry cycles its route, snapping to each
//! waypoint in order.

use super::*;
use crate::game_loop::space::boats;

use data::model::boat::{
    Boat, DockSchedule, DwellStage, Fare, InVehicle, RouteDef, RouteId, VehiclePathPoint,
};
use data::model::components::space::Position;

/// Scan `packets` for a ferry `CreatureSay` (SAY2, `ChatType::Boat`) carrying
/// `msg_id` in its message-id slot (opcode, i32 objId=0, i32 chatType,
/// i32 charId, i32 messageId).
fn boat_announced(packets: &[Vec<u8>], msg_id: u32) -> bool {
    packets.iter().any(|p| {
        p.len() >= 17
            && p[0] == server_packets::opcodes::SAY2
            && i32::from_le_bytes([p[5], p[6], p[7], p[8]])
                == data::enums::ChatType::Boat.client_id()
            && i32::from_le_bytes([p[13], p[14], p[15], p[16]]) == msg_id as i32
    })
}

/// A non-dock waypoint at `(x, y)` with test-scale speeds.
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

/// A harbor waypoint at `(x, y)` carrying the route's schedule 0.
pub(crate) fn dock(x: i32, y: i32) -> VehiclePathPoint {
    VehiclePathPoint {
        dock: true,
        schedule: Some(0),
        ..wp(x, y)
    }
}

/// Register `def` and spawn a ferry on it.
fn spawn_on(world: &mut World, def: RouteDef) -> i32 {
    let route = world.boat_routes.register(def);
    boats::spawn_boat(world, route, 0)
}

/// A free (no-fare) harbor.
fn free_fare() -> Fare {
    Fare {
        ticket_item_id: 0,
        oust_x: 0,
        oust_y: 0,
        oust_z: 0,
    }
}

/// A short synthetic route (the real ferry legs are thousands of units apart,
/// so their travel times would need thousands of test ticks).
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

    let pos = |w: &World| -> (i32, i32) {
        let p = w.objects.get_component::<Position>(&boat).unwrap();
        (p.x, p.y)
    };

    // Spawns docked at the last waypoint, already sailing toward waypoint 0.
    assert_eq!(
        pos(&world),
        (1600, 1000),
        "starts at the dock (last waypoint)"
    );

    // Waypoint 0 is 400 units off at speed 200 → ~2 s → ~20 ticks.
    advance_ticks(&mut world, 21);
    assert_eq!(pos(&world), (1200, 1000), "arrived at waypoint 0");

    // Each remaining leg is 200 units → ~10 ticks.
    advance_ticks(&mut world, 11);
    assert_eq!(pos(&world), (1400, 1000), "→ waypoint 1");
    advance_ticks(&mut world, 11);
    assert_eq!(pos(&world), (1600, 1000), "→ waypoint 2");

    // The cycle wraps back to waypoint 0.
    advance_ticks(&mut world, 21);
    assert_eq!(pos(&world), (1200, 1000), "loops back to waypoint 0");
}

#[test]
fn all_three_ferries_spawn_docked() {
    let (mut world, _tx, _db, _l) = test_world();
    boats::spawn_boats(&mut world);

    // Collect every spawned ferry's route.
    let mut routes: Vec<RouteId> = Vec::new();
    world.objects.for_each_mut::<&Boat>(|boat| {
        // Each ferry begins anchored at a harbor, so it is boardable at boot.
        assert!(!boat.moving, "ferry starts anchored at a dock");
        routes.push(boat.route);
    });

    assert_eq!(routes.len(), 3, "Salvation's three ferries spawn");

    for &id in &routes {
        assert!(
            world.boat_routes.get(id).waypoints.last().unwrap().dock,
            "every route ends at a dock (the ferry spawns anchored there)"
        );
    }

    // The two point-to-point ferries have two harbors; the Innadril scenic
    // tour loops through a single harbor. Match the multiset of dock counts.
    let mut dock_counts: Vec<usize> = routes
        .iter()
        .map(|&id| {
            world
                .boat_routes
                .get(id)
                .waypoints
                .iter()
                .filter(|p| p.dock)
                .count()
        })
        .collect();
    dock_counts.sort_unstable();
    assert_eq!(
        dock_counts,
        vec![1, 2, 2],
        "Innadril tour has one harbor, the other two ferries two each"
    );

    // Every harbor on every ferry now carries a departure-announcement schedule
    // whose final stage departs silently (empty) — never; it always shouts.
    for &id in &routes {
        let def = world.boat_routes.get(id);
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
            assert_eq!(
                sched.stages.last().unwrap().then_ms,
                0,
                "the final stage departs immediately after its shout"
            );
        }
    }
}

/// A dock schedule short enough (test-scale) that the staged dwell can be
/// driven in a handful of ticks instead of ten minutes.
fn test_dock_sched() -> DockSchedule {
    DockSchedule {
        char_id: 801,
        fare: free_fare(), // free passage — no fare interaction in this test
        voyage: vec![],
        busy: None,
        sound: None,
        stages: vec![
            DwellStage {
                messages: vec![7001, 7002], // arrival shout
                then_ms: 500,
            },
            DwellStage {
                messages: vec![7003], // "leaving soon"
                then_ms: 300,
            },
            DwellStage {
                messages: vec![7004], // "leaving now" → depart
                then_ms: 0,
            },
        ],
    }
}

/// A two-waypoint route whose harbor (1000, 1000) carries `sched`.
fn route(sched: DockSchedule) -> RouteDef {
    RouteDef {
        waypoints: vec![wp(1200, 1000), dock(1000, 1000)],
        schedules: vec![sched],
    }
}

#[test]
fn dock_dwell_announces_each_stage_then_departs() {
    let (mut world, _tx, _db, _l) = test_world();
    // A player waiting at the harbor hears the ferry announcements.
    let mut rx = ingame_player(&mut world, 42, 500, 1000, 1000, -3600);

    let boat = spawn_on(&mut world, route(test_dock_sched()));

    let moving = |w: &World| w.objects.get_component::<Boat>(&boat).unwrap().moving;

    // Spawns anchored at the harbor and immediately shouts its arrival stage.
    assert!(!moving(&world), "anchored on arrival");
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7001), "arrival announcement broadcast");
    assert!(boat_announced(&p, 7002), "second arrival line broadcast");
    assert!(!boat_announced(&p, 7003), "later stages have not fired yet");

    // Stage 1 fires after 500 ms (~5 ticks).
    advance_ticks(&mut world, 6);
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7003), "\"leaving soon\" stage broadcast");
    assert!(!moving(&world), "still anchored between stages");

    // Stage 2 (final) fires after a further 300 ms → shout, then weigh anchor.
    advance_ticks(&mut world, 4);
    let p = drain(&mut rx);
    assert!(boat_announced(&p, 7004), "\"leaving now\" stage broadcast");
    assert!(moving(&world), "ferry set sail after the last stage");
    assert_eq!(
        world.objects.get_component::<Boat>(&boat).unwrap().leg,
        0,
        "departed toward the next leg (index 0)"
    );
}

/// "Boat Ticket: Talking Island to Gludin" — a real EtcItem used as the fare.
const BOAT_TICKET: i32 = 1074;

/// A dock schedule whose harbor charges a boat ticket on departure and puts
/// ticketless riders ashore at (900, 900).
fn fare_dock_sched() -> DockSchedule {
    DockSchedule {
        char_id: 801,
        fare: Fare {
            ticket_item_id: BOAT_TICKET,
            oust_x: 900,
            oust_y: 900,
            oust_z: -3600,
        },
        voyage: vec![],
        busy: None,
        sound: None,
        stages: vec![
            DwellStage {
                messages: vec![7001],
                then_ms: 300,
            },
            DwellStage {
                messages: vec![7002],
                then_ms: 0,
            },
        ],
    }
}

#[test]
fn departing_ferry_collects_tickets_and_ousts_stowaways() {
    let (mut world, _tx, _db, _l) = test_world();
    // Two players board at the harbor: one holds a ticket, one is a stowaway.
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

    // Advance through the dwell (300 ms + final stage) → departure charges fare.
    advance_ticks(&mut world, 5);
    assert!(
        world.objects.get_component::<Boat>(&boat).unwrap().moving,
        "ferry departed"
    );

    // The ticket-holder rode on, their ticket consumed.
    assert!(
        world.objects.get_component::<InVehicle>(&100).is_some(),
        "paying passenger rode on"
    );
    let tickets_left = world
        .objects
        .get_component::<Inventory>(&100)
        .unwrap()
        .count_of(BOAT_TICKET);
    assert_eq!(tickets_left, 0, "the ticket was collected");

    // The stowaway was put ashore.
    assert!(
        world.objects.get_component::<InVehicle>(&200).is_none(),
        "stowaway removed from the boat"
    );
    let pos = world.objects.get_component::<Position>(&200).unwrap();
    assert_eq!((pos.x, pos.y), (900, 900), "stowaway teleported ashore");
}

#[test]
fn walking_on_deck_moves_the_seat_and_broadcasts() {
    use network::server_packets::opcodes;
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);

    // Board the anchored ferry at seat origin, then drain the boarding packets.
    let boat = spawn_on(&mut world, route(test_dock_sched()));
    boats::board(&mut world, 100, boat, (0, 0, 0));
    let _ = drain(&mut rx);

    // Walk across the deck: seat origin (0,0,0) → (50, -20, 0).
    boats::move_in_vehicle(&mut world, 100, boat, (50, -20, 0), (0, 0, 0));
    let iv = world.objects.get_component::<InVehicle>(&100).unwrap();
    assert_eq!(
        (iv.seat_x, iv.seat_y, iv.seat_z),
        (50, -20, 0),
        "the rider's seat moved to the new deck spot"
    );
    // The world position stays the boat's (1000,1000): Java's deck walk
    // only moves `_inVehiclePosition`.
    let pos = world.objects.get_component::<Position>(&100).unwrap();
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

    // A zero-length move is a stop request → StopMoveInVehicle, seat unchanged.
    boats::move_in_vehicle(&mut world, 100, boat, (50, -20, 0), (50, -20, 0));
    let iv = world.objects.get_component::<InVehicle>(&100).unwrap();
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

/// A dock whose ferry, after departing, shouts an in-transit arrival message
/// 200 ms into the voyage.
fn voyage_dock_sched() -> DockSchedule {
    DockSchedule {
        char_id: 801,
        fare: free_fare(),
        voyage: vec![(200, vec![8001])],
        busy: None,
        sound: None,
        stages: vec![
            DwellStage {
                messages: vec![7001],
                then_ms: 100,
            },
            DwellStage {
                messages: vec![7002],
                then_ms: 0,
            },
        ],
    }
}

fn voyage_route() -> RouteDef {
    RouteDef {
        // A distant waypoint so the ferry is still sailing when the shout fires.
        waypoints: vec![wp(3000, 1000), dock(1000, 1000)],
        schedules: vec![voyage_dock_sched()],
    }
}

#[test]
fn in_transit_arrival_shout_fires_while_sailing_then_stops_once_docked() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);

    let boat = spawn_on(&mut world, voyage_route());
    // Drain the arrival dwell shout; advance through the 100 ms dwell → depart.
    let _ = drain(&mut rx);
    advance_ticks(&mut world, 2);
    assert!(
        world.objects.get_component::<Boat>(&boat).unwrap().moving,
        "ferry is sailing"
    );

    // ~200 ms into the voyage the in-transit shout fires (still sailing).
    advance_ticks(&mut world, 3);
    let p = drain(&mut rx);
    assert!(
        boat_announced(&p, 8001),
        "the in-transit arrival shout was broadcast"
    );

    // A voyage shout that arrives after the ferry has docked is dropped.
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

/// **`CannotMoveAnymoreInVehicle` (0x76) parks the rider at a deck spot.**
///
/// The deck-walking twin of `CannotMoveAnymore`: what changes is the *seat
/// offset*, so the rider keeps riding rather than being left at a world
/// coordinate the boat is about to sail away from.
#[test]
fn a_stop_on_deck_updates_the_seat_and_heading() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    let boat = spawn_on(&mut world, route(fare_dock_sched()));
    boats::board(&mut world, 100, boat, (0, 0, 0));
    drain(&mut rx);

    let mut body = vec![cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE];
    for v in [boat, 40, -15, 0, 12345] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    on_packet(&mut world, 1, body);

    let iv = world.objects.get_component::<InVehicle>(&100).unwrap();
    assert_eq!(
        (iv.seat_x, iv.seat_y, iv.seat_z),
        (40, -15, 0),
        "seat moved"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Position>(&100)
            .unwrap()
            .heading,
        12345,
        "and the heading was committed"
    );
    assert!(
        has_opcode(
            &drain(&mut rx),
            server_packets::opcodes::STOP_MOVE_IN_VEHICLE
        ),
        "the stop is broadcast, the mover included"
    );
}

/// **A stop naming a boat the player is not on changes nothing.** Java checks
/// the wire's boat id against the one they are actually aboard, which is what
/// stops a forged packet re-seating someone onto another ship.
#[test]
fn a_stop_on_deck_for_the_wrong_boat_is_ignored() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, -3600);
    let boat = spawn_on(&mut world, route(fare_dock_sched()));
    boats::board(&mut world, 100, boat, (7, 7, 0));
    drain(&mut rx);

    let mut body = vec![cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE];
    for v in [boat + 999, 40, -15, 0, 12345] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    on_packet(&mut world, 1, body);

    let iv = world.objects.get_component::<InVehicle>(&100).unwrap();
    assert_eq!((iv.seat_x, iv.seat_y), (7, 7), "the seat is untouched");
    assert!(drain(&mut rx).is_empty(), "and nothing is broadcast");
}

/// The route whose harbors are at `dock_xy`, of the ferries `spawn_boats` made.
fn spawned_route(world: &mut World, dock_xy: (i32, i32)) -> (i32, RouteId) {
    let mut found = None;
    world.objects.for_each_mut::<(&Boat, &Position)>(|(b, p)| {
        if (p.x, p.y) == dock_xy {
            found = Some(b.route);
        }
    });
    let route = found.expect("a ferry docked there");
    let oid = *world
        .boats
        .iter()
        .find(|&&oid| {
            world
                .objects
                .get_component::<Boat>(&oid)
                .is_some_and(|b| b.route == route)
        })
        .unwrap();
    (oid, route)
}

/// `BoatGludinRune`: docked at Gludin at boot, Gludin's fare is ticket 7905
/// and Rune's 7904, and the Gludin departure says Rune (F166: Java's 1624
/// says Gludin).
#[test]
fn gludin_rune_ferry_runs_salvations_route() {
    let (mut world, _tx, _db, _l) = test_world();
    boats::spawn_boats(&mut world);
    let (_, route) = spawned_route(&mut world, (-95686, 150514));
    let def = world.boat_routes.get(route);
    let docks: Vec<&VehiclePathPoint> = def.waypoints.iter().filter(|p| p.dock).collect();
    assert_eq!(
        docks.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
        vec![(34381, -37680), (-95686, 150514)],
        "Rune, then back to Gludin"
    );
    let gludin = &def.schedules[docks[1].schedule.unwrap() as usize];
    let rune = &def.schedules[docks[0].schedule.unwrap() as usize];
    assert_eq!(gludin.fare.ticket_item_id, 7905);
    assert_eq!(rune.fare.ticket_item_id, 7904);
    assert_eq!(gludin.stages[0].messages, vec![986, 1625]);
    assert_eq!(gludin.stages.last().unwrap().messages, vec![1629]);
    assert_eq!(rune.stages[0].messages, vec![1620, 980]);
    assert_eq!(rune.stages.last().unwrap().messages, vec![1624]);
    assert_eq!(
        gludin.voyage[0],
        (250_000, vec![1634]),
        "15 minutes to Rune"
    );
    assert_eq!(rune.voyage[0], (60_000, vec![1630]), "15 minutes to Gludin");
}

/// Each Rune↔Primeval harbor's second arrival line names the other harbor.
#[test]
fn rune_primeval_arrival_lines_name_the_next_harbor() {
    let (mut world, _tx, _db, _l) = test_world();
    boats::spawn_boats(&mut world);
    let (_, route) = spawned_route(&mut world, (34381, -37680));
    let def = world.boat_routes.get(route);
    let first_stage = |xy: (i32, i32)| {
        let dock = def.waypoints.iter().find(|p| (p.x, p.y) == xy).unwrap();
        def.schedules[dock.schedule.unwrap() as usize].stages[0]
            .messages
            .clone()
    };
    assert_eq!(
        first_stage((10342, -27279)),
        vec![1988, 1989],
        "Primeval: for Rune"
    );
    assert_eq!(
        first_stage((34381, -37680)),
        vec![1620, 1991],
        "Rune: for Primeval"
    );
}

/// A ferry is part of the visibility system: a player who comes into range
/// is sent its `VehicleInfo`, and one who leaves gets a `DeleteObject`.
#[test]
fn a_ferry_is_shown_to_a_player_who_comes_into_range() {
    let (mut world, _tx, _db, _l) = test_world();
    let boat = spawn_on(&mut world, test_route());
    let (bx, by) = {
        let p = world.objects.get_component::<Position>(&boat).unwrap();
        (p.x, p.y)
    };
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
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::DELETE_OBJECT
                && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == boat),
        "DeleteObject on leaving"
    );
}

/// A ferry that sails out of a player's view is removed for them at the
/// waypoint where it crosses into another region.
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
    // Sail the dwell and the leg out of the player's view.
    for _ in 0..20_000 {
        advance_ticks(&mut world, 1);
        let at = world.objects.get_component::<Position>(&boat).unwrap().x;
        if at == far {
            break;
        }
    }
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::DELETE_OBJECT
                && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == boat),
        "the departed ferry is deleted for the player left on the dock"
    );
}
