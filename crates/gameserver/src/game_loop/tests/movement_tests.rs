use super::*;
use crate::game_loop::client::actions;
use crate::game_loop::combat::death;
/// A move click during a cast is rejected (ActionFailed, cast keeps going)
/// but saved as the next intention, and the move starts by itself once the
/// cast stops — Java `PlayerAI.onIntentionMoveTo`'s `saveNextIntention` +
/// `onEvtFinishCasting`.
#[test]
fn move_click_during_cast_is_queued_and_replayed_when_cast_stops() {
    use data::model::components::combat::QueuedAction;

    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&3001)
        .unwrap()
        .run_spd = 100.0;
    world
        .objects
        .get_component_mut::<Speeds>(&3001)
        .unwrap()
        .running = true;

    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
    drain(&mut a_rx);
    drain(&mut b_rx);

    // Click to move mid-cast: rejected, cast intact, click remembered.
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(a_rx.try_recv().is_err(), "nothing else while the cast runs");
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "the cast is not aborted"
    );
    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "no move yet"
    );
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::Move { .. })
    ));

    // Launch (35 ticks) + finish (5 more, coolTime 0 frees the slot): the
    // queued click replays through the normal move pipeline.
    advance_ticks(&mut world, 45);
    assert!(!world.objects.has_component::<Casting>(&3001));
    assert!(
        !world.objects.has_component::<QueuedAction>(&3001),
        "queue consumed"
    );
    let mv = world
        .objects
        .get_component::<Movement>(&3001)
        .expect("move started at cast end");
    assert_eq!((mv.0.dest_x, mv.0.dest_y), (500, 0));
    let a_packets = drain(&mut a_rx);
    assert!(
        a_packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_LOCATION)
    );
    let b_packets = drain(&mut b_rx);
    assert!(
        b_packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_LOCATION)
    );
}

/// A move click mid-swing waits out the swing (Java `onIntentionMoveTo`'s
/// `isAttackingNow` branch) and starts at swing end via `AttackFinish`; the
/// attack intention stands until then.
#[test]
fn move_click_mid_swing_defers_to_swing_end() {
    use data::model::components::combat::QueuedAction;

    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 21;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 100_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    drain(&mut a_rx);
    let swing_end = world
        .objects
        .get_component::<model::components::combat::AttackState>(&3001)
        .unwrap()
        .attack_end_tick;

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "no move mid-swing"
    );
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&3001),
            Some(Intent(model::PlayerIntent::Attack { .. }))
        ),
        "the attack intention stands until the saved move replays"
    );
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::Move { .. })
    ));

    let remaining = swing_end - world.tick;
    advance_ticks(&mut world, remaining);
    let mv = world
        .objects
        .get_component::<Movement>(&3001)
        .expect("move started at swing end");
    assert_eq!((mv.0.dest_x, mv.0.dest_y), (500, 0));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "MOVE_TO replaced the attack"
    );
}

/// `MoveToLocation` starts a move: `move_data` is set, a
/// `MoveToLocation` is sent to the mover (the client only starts walking
/// on the server's confirmation) and broadcast to other players, and
/// `movement::tick` interpolates the position over the precomputed tick
/// count before snapping to the destination and clearing `move_data` on
/// arrival.
#[test]
fn move_to_location_interpolates_and_arrives() {
    let (mut world, ..) = test_world();
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 0, 0, 0);
    let mut bystander_rx = ingame_player(&mut world, 2, 4002, 500, 500, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .running = true;

    handle_move_to_location(&mut world, 1, &move_body((1000, 0, 0), (0, 0, 0), 1));

    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
    assert!(
        mover_rx.try_recv().is_err(),
        "exactly one packet to the mover"
    );
    assert_eq!(
        bystander_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );

    let total_ticks = world
        .objects
        .get_component::<Movement>(&4001)
        .unwrap()
        .0
        .total_ticks;
    assert_eq!(
        total_ticks, 100,
        "distance 1000 / speed 100 * 10 ticks-per-sec"
    );

    // Half way: linear interpolation.
    world.tick += total_ticks / 2;
    crate::game_loop::space::movement::tick(&mut world);
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!((pos.x, pos.y, pos.z), (500, 0, 0));
    assert!(world.objects.has_component::<Movement>(&4001));

    // The rest of the way: a fraction of exactly 1 is still a step
    // (`updatePosition` arrives only past 1), so it stands on the spot...
    world.tick += total_ticks / 2;
    crate::game_loop::space::movement::tick(&mut world);
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!((pos.x, pos.y, pos.z), (1000, 0, 0));
    assert!(world.objects.has_component::<Movement>(&4001));
    // ...and arrives on the next update: move data cleared, no StopMove.
    world.tick += 1;
    crate::game_loop::space::movement::tick(&mut world);
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!((pos.x, pos.y, pos.z), (1000, 0, 0));
    assert!(!world.objects.has_component::<Movement>(&4001));
}

/// Java's `MoveToLocation` early-returns with `StopMove` +
/// `ActionFailed` when the client's echoed origin equals its target
/// (used by the client as an explicit "stop" signal) — no movement state
/// is set. `stopMove(getLocation())` revalidates the zone before the
/// `StopMove`, so this first revalidation's compass code leads.
#[test]
fn move_to_location_same_origin_and_target_sends_stop_move() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 10, 20, 30);

    handle_move_to_location(
        &mut world,
        1,
        &move_body((100, 100, 100), (100, 100, 100), 1),
    );

    let opcodes: Vec<u8> = drain(&mut rx).iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        vec![
            server_packets::opcodes::EX,
            server_packets::opcodes::STOP_MOVE,
            server_packets::opcodes::ACTION_FAIL,
        ]
    );
    assert!(!world.objects.has_component::<Movement>(&5001));
}

/// A click past a geodata wall used to just clamp; now a clamp that
/// shortens the move by > 30 units defers the move to the path worker
/// (Java: `CellPathFinding.findPath` inline): nothing moves yet, a
/// `PathWait` marks the pending request, and no packet is sent.
#[test]
fn move_blocked_by_wall_defers_to_path_worker() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 8, 8, 0); // cell 0
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;

    // Click to cell 20 (x = 328), on the far side of the wall at cell 10:
    // the clamp to cell 9 (x = 152) shortens 320 → 144, well over 30.
    handle_move_to_location(&mut world, 1, &move_body((328, 8, 0), (8, 8, 0), 1));

    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "move deferred, not started"
    );
    assert!(
        world
            .objects
            .has_component::<model::components::space::PathWait>(&4001)
    );
    assert!(
        mover_rx.try_recv().is_err(),
        "no packet until the path reply lands"
    );
}

/// A clamp of ≤ 30 units starts the move directly with the clamped
/// destination (`GeoEngine.getValidLocation` in `Creature.moveToLocation`) —
/// no pathfinding round-trip.
#[test]
fn move_destination_is_clamped_by_geodata() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 120, 8, 0); // cell 7
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;

    // Click just past the wall (cell 11, x = 176; a click into the wall
    // cell itself is refused, as `isCompletelyBlocked`): clamped to cell 9
    // (x = 152), only 24 units short of the request.
    handle_move_to_location(&mut world, 1, &move_body((176, 8, 0), (120, 8, 0), 1));

    let md = world
        .objects
        .get_component::<Movement>(&4001)
        .map(|m| m.0.clone())
        .expect("move must start");
    assert_eq!(
        (md.dest_x, md.dest_y),
        (152, 8),
        "clamped to cell 9, before the wall"
    );
    let pkt = mover_rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::MOVE_TO_LOCATION);
    let dest_x = i32::from_le_bytes(pkt[5..9].try_into().unwrap());
    assert_eq!(
        dest_x, 152,
        "MoveToLocation carries the clamped destination"
    );
}

/// `moveToLocation` with no path found: Java no longer refuses the move — the
/// "Verify destination" block clamps the walk to the last reachable point, so
/// the player runs up to the wall instead of standing still.
#[test]
fn no_path_walks_up_to_the_obstacle() {
    use data::model::components::space::PathWait;
    use geo::worker::PathEvent;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 8, 8, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;
    handle_move_to_location(&mut world, 1, &move_body((328, 8, 0), (8, 8, 0), 1));
    let seq = world
        .objects
        .get_component::<PathWait>(&4001)
        .expect("the clamp hands the click to the path worker")
        .seq;
    while mover_rx.try_recv().is_ok() {}

    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: 4001,
            to: (328, 8, 0),
            path: None,
        },
    );
    let md = world
        .objects
        .get_component::<Movement>(&4001)
        .map(|m| m.0.clone())
        .expect("the move starts anyway");
    assert_eq!((md.dest_x, md.dest_y), (152, 8), "up to the wall");
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
}

/// A re-click onto the geodata cell already being pathed to is ignored with
/// an `ActionFailed` (`moveToLocation`'s `isOnGeodataPath` branch).
#[test]
fn a_reclick_on_the_pathed_cell_is_answered_with_action_failed() {
    use data::model::movement::GeoPath;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 8, 8, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;
    handle_move_to_location(&mut world, 1, &move_body((100, 8, 0), (8, 8, 0), 1));
    let (gtx, gty) = (world.geo.get_geo_x(100), world.geo.get_geo_y(8));
    world
        .objects
        .get_component_mut::<Movement>(&4001)
        .expect("the walk started")
        .0
        .geo_path = Some(GeoPath {
        points: vec![(50, 8, 0), (80, 8, 0), (100, 8, 0)],
        index: 0,
        accurate_tx: 100,
        accurate_ty: 8,
        gtx,
        gty,
    });
    while mover_rx.try_recv().is_ok() {}
    handle_move_to_location(&mut world, 1, &move_body((100, 8, 0), (8, 8, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap(),
        network::server_packets::action_failed()
    );
}

/// Full pathfinding round-trip against a real path-worker thread: a click
/// across a walled-off area (with a gap further south) starts a
/// multi-segment route move once the worker replies, route advances
/// broadcast `MoveToLocation` per segment, and the mover arrives at the
/// exact requested destination on the far side of the wall.
#[test]
fn path_worker_round_trip_walks_around_wall() {
    use data::config::geoengine::PathConfig;
    use data::model::components::space::PathWait;
    use geo::{synthetic_region, wall_column_with_gap};

    let (mut world, ..) = test_world();
    // Mid-region wall at cell x == 10 with a gap at y ∈ [1010, 1014) — far
    // from region edges so the search can't skirt through unloaded void.
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, synthetic_region(wall_column_with_gap(1010..1014)));
    let (req_tx, req_rx) = std::sync::mpsc::channel();
    let (ev_tx, ev_rx) = std::sync::mpsc::channel();
    let worker = geo::worker::spawn(
        world.geo.clone(),
        PathConfig::default(),
        req_rx,
        crate::game_loop::channel::path_event_tx(ev_tx),
    );
    world.path = req_tx;

    // Player at cell (0, 1000) = (8, 16008); click to cell (20, 1000).
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 8, 16008, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;
    handle_move_to_location(&mut world, 1, &move_body((328, 16008, 0), (8, 16008, 0), 1));
    assert!(world.objects.has_component::<PathWait>(&4001));

    // The reply normally lands via the unified event channel.
    let ev = match ev_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("worker reply")
    {
        crate::game_loop::channel::GameEvent::Path(ev) => ev,
        _ => unreachable!("the path worker only sends path events"),
    };
    handle_path_result(&mut world, ev);
    assert!(!world.objects.has_component::<PathWait>(&4001));

    let md = world
        .objects
        .get_component::<Movement>(&4001)
        .map(|m| m.0.clone())
        .expect("route move started");
    let path = md.geo_path.expect("move carries the geodata route");
    assert_eq!(path.index, 0);
    assert!(
        path.points.len() > 1,
        "walking around needs several segments"
    );
    assert_eq!((path.accurate_tx, path.accurate_ty), (328, 16008));
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );

    // Walk the whole route: each segment completion advances to the next
    // point and broadcasts another MoveToLocation; the last one arrives.
    let mut advances = 0;
    for _ in 0..10_000 {
        if !world.objects.has_component::<Movement>(&4001) {
            break;
        }
        world.tick += 1;
        visibility::movement_tick(&mut world);
        // Count segment-advance MoveToLocation broadcasts; ignore other
        // legitimate mid-walk packets (e.g. ExSetCompassZoneCode when the
        // route crosses into a different compass zone code).
        while let Ok(pkt) = mover_rx.try_recv() {
            if pkt[0] == server_packets::opcodes::MOVE_TO_LOCATION {
                advances += 1;
            }
        }
    }
    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "route must complete"
    );
    assert!(advances >= 1, "route advances broadcast MoveToLocation");
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (328, 16008),
        "arrived at the exact requested destination"
    );

    drop(world);
    worker.join().unwrap();
}

/// Standing right at the wall, a click into it clamps the whole path away
/// (distance < 1) — Java cancels the movement with `ActionFailed`.
#[test]
fn move_into_wall_from_adjacent_cell_is_cancelled() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut mover_rx = ingame_player(&mut world, 1, 4001, 152, 8, 0); // cell 9
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;

    handle_move_to_location(&mut world, 1, &move_body((168, 8, 0), (152, 8, 0), 1));

    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "no movement into the wall"
    );
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(mover_rx.try_recv().is_err());
}

/// `ValidatePosition` reconciliation, one branch at a time: a plausible
/// climb (|dz| 200..1500, near the last reported client z) adopts the
/// client z; moderate 2D drift is answered with `ValidateLocation` and
/// the server keeps its position; a desync beyond one second of movement
/// snaps the server to the client, geodata-correcting z downwards.
#[test]
fn validate_position_reconciles_client_and_server() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
        speeds.run_spd = 600.0;
        speeds.running = true;
    }
    // The enter-world revalidate pushes the initial compass code; do it here
    // so the reconciliation branches below are packet-exact.
    zones::revalidate_zone(&mut world, 4001, true);
    drain(&mut rx);

    // Climb: z 0 → 300 with matching client-z history — trusted, silent.
    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 300, 0));
    assert_eq!(
        world.objects.get_component::<Position>(&4001).unwrap().z,
        300
    );
    assert!(rx.try_recv().is_err(), "no correction for a trusted climb");

    // Drift: diffSq 270400 ∈ (250000, 360000), within move speed (600) —
    // server answers ValidateLocation and stays put.
    handle_validate_position(&mut world, 1, &validate_position_body(1520, 1000, 300, 0));
    assert_eq!(
        world.objects.get_component::<Position>(&4001).unwrap().x,
        1000,
        "server position kept on drift"
    );
    let pkt = rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::VALIDATE_LOCATION);
    assert!(rx.try_recv().is_err());

    // Desync: 2000 units in one report — snap to the client, with z
    // pulled onto the geodata ground (server was above the client).
    handle_validate_position(&mut world, 1, &validate_position_body(3000, 1000, 0, 0));
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (3000, 1000, 0),
        "snapped, z on the geodata floor"
    );
    let c = world.objects.get_component::<ClientPos>(&4001).unwrap();
    assert_eq!((c.x, c.y, c.z), (3000, 1000, 0));
}

/// F278: a flyer or swimmer who went down and is out of sync keeps the
/// client's z. Java's stale `realZ` would put them on the geodata ground
/// (z 0 here), the terrain under the wyvern or the sea floor.
#[test]
fn validate_position_descending_flyer_or_swimmer_keeps_client_z() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);

    // Wyvern rider at z 1500 reports 2000 units east and 700 lower.
    let _rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 1500);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
        speeds.run_spd = 600.0;
        speeds.running = true;
    }
    world
        .objects
        .get_component_mut::<Player>(&4001)
        .unwrap()
        .mount_type = 2;
    // Set the server z outright: the old-z code would ground anything above 800.
    world
        .objects
        .get_component_mut::<Position>(&4001)
        .unwrap()
        .z = 1500;
    handle_validate_position(&mut world, 1, &validate_position_body(3000, 1000, 800, 0));
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (3000, 1000, 800),
        "flyer stays aloft"
    );

    // Swimmer at z 300 reports 2000 units east and 200 lower (under the
    // fall threshold, so the fall check stays out of it).
    let _rx = ingame_player(&mut world, 2, 4002, 1000, 1000, 300);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4002).unwrap();
        speeds.swim_run_spd = 600.0;
        speeds.running = true;
        speeds.swimming = true;
    }
    world
        .objects
        .get_component_mut::<Position>(&4002)
        .unwrap()
        .z = 300;
    handle_validate_position(&mut world, 2, &validate_position_body(3000, 1000, 100, 0));
    let pos = world.objects.get_component::<Position>(&4002).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (3000, 1000, 100),
        "swimmer stays in the water"
    );
}

/// `ValidatePosition` is ignored while teleporting (Java's `isTeleporting()`
/// bail): during a far teleport the client keeps reporting its OLD position
/// until the destination region loads — without the bail the desync snap
/// reverts the teleport and the client hangs on the loading screen
/// (gatekeeper → Elven Ruins regression).
#[test]
fn validate_position_ignored_while_teleporting() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    death::teleport_player(&mut world, 4001, 48765, 248461, -6160);
    // The "teleport finished" packet must reach the player, or the client
    // never leaves the loading screen.
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_TELEPORT_TO_LOCATION_ACTIVATE),
        "ExTeleportToLocationActivate sent to the teleporting player"
    );

    // The stale in-flight report from the old spot must not move the server.
    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    let pos = *world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (48765, 248461, -6155),
        "teleport destination kept (z lifted by 5)"
    );
    assert!(
        rx.try_recv().is_err(),
        "no correction packet while teleporting"
    );

    // Appearing completes the teleport; afterwards reports count again.
    death::handle_appearing(&mut world, 1);
    assert!(
        !world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .teleporting
    );
    handle_validate_position(
        &mut world,
        1,
        &validate_position_body(48765, 248461, -6160, 0),
    );
    let c = world.objects.get_component::<ClientPos>(&4001).unwrap();
    assert_eq!(
        (c.x, c.y, c.z),
        (48765, 248461, -6160),
        "client pos tracked again"
    );
}

/// `TeleportWatchdogTimeout = 0` (Java's default and this dist) leaves the
/// feature off: nothing is armed, and a client that never sends `Appearing`
/// stays in the teleporting state indefinitely — retail behaviour, which is
/// exactly what the watchdog exists to opt out of.
#[test]
fn teleport_watchdog_off_by_default() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let _rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    assert_eq!(world.cfg.character.teleport_watchdog_timeout_ticks, 0);

    death::teleport_player(&mut world, 4001, 48765, 248461, -6160);
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "nothing armed while the feature is disabled"
    );

    world.tick += 10_000; // ~16 minutes
    death::teleport_watchdog_tick(&mut world);
    assert!(
        world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .teleporting,
        "still waiting on the client — the server never steps in"
    );
}

/// Java `TeleportWatchdogTask`: with a timeout configured, a teleport whose
/// `Appearing` never arrives is completed server-side once the deadline
/// passes, instead of leaving the character decayed out of the world forever.
#[test]
fn teleport_watchdog_forces_completion_when_appearing_never_arrives() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    world.cfg.character.teleport_watchdog_timeout_ticks = 600; // 60 s
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);

    death::teleport_player(&mut world, 4001, 48765, 248461, -6160);
    assert_eq!(
        world.teleport_watchdog_due.get(&4001),
        Some(&(world.tick + 600)),
        "armed for tick + timeout"
    );
    let _ = drain(&mut rx);

    // One tick short of the deadline: still the client's turn.
    world.tick += 599;
    death::teleport_watchdog_tick(&mut world);
    assert!(
        world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .teleporting,
        "watchdog must not fire early"
    );

    world.tick += 1;
    death::teleport_watchdog_tick(&mut world);
    assert!(
        !world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .teleporting,
        "watchdog completed the teleport (Java onTeleported)"
    );
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "the fired entry is retired, not left to fire again"
    );
    // `onTeleported` → spawnMe + fresh UserInfo (0x32), same as the Appearing
    // path — the client is what would otherwise still be on a black screen.
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == 0x32),
        "the player is told about themselves at the destination"
    );
}

/// The client answering in time cancels the watchdog (Java
/// `setTeleporting(false)` → `_teleportWatchdog.cancel(false)`). Without the
/// cancel a stale entry would fire into the *next* teleport and complete it
/// early, spawning the character in before their client had loaded.
#[test]
fn appearing_cancels_the_watchdog_so_the_next_teleport_arms_fresh() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    world.cfg.character.teleport_watchdog_timeout_ticks = 600;
    let _rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);

    death::teleport_player(&mut world, 4001, 48765, 248461, -6160);
    death::handle_appearing(&mut world, 1);
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "completed teleport leaves no armed watchdog"
    );

    // A second teleport 30 s later gets its own full window, not the remains
    // of the first one's.
    world.tick += 300;
    death::teleport_player(&mut world, 4001, 1000, 1000, 0);
    assert_eq!(
        world.teleport_watchdog_due.get(&4001),
        Some(&(world.tick + 600))
    );
}

/// A move click while walking to cast abandons the cast intention (Java: the
/// new MOVE_TO intention replaces CAST) — the player never casts.
#[test]
fn move_click_cancels_walk_to_cast() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 10;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(world.objects.has_component::<Intent>(&3001));

    handle_move_to_location(&mut world, 1, &move_body((0, 300, 0), (0, 0, 0), 1));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "move click drops the walk-to-cast"
    );
    advance_world(&mut world, 60);
    assert!(!world.objects.has_component::<Casting>(&3001));
    let packets = drain(&mut a_rx);
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "the cast never fires"
    );
}

/// Selecting another target mid-walk must NOT drop the cast: Java's
/// `RequestTargetCanceld` (which the client also sends on a target switch)
/// never touches the AI intention, and `thinkCast` casts at the intention's
/// snapshotted target even after a re-target.
#[test]
fn retarget_mid_walk_keeps_cast_intent() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_a = NPC_OID + 60;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_a, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "walk-to-cast started"
    );

    // Walk a couple of ticks, then switch to monster B — the client emits
    // a target cancel followed by the new select click.
    advance_world(&mut world, 2);
    let npc_b = NPC_OID + 61;
    let (npc, extra) = model::npc::Npc::for_test(npc_b, 40001, 300, 300, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_b);
    world.objects.spawn(npc_b, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_b, cs);
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    handle_action(&mut world, 1, &action_body(npc_b, 0));
    drain(&mut a_rx);

    assert!(
        world.objects.has_component::<Intent>(&3001),
        "re-target must not drop the cast intent"
    );
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(npc_b),
        "target switched to B"
    );
    advance_world(&mut world, 60);
    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "cast fires at the snapshotted target after the walk"
    );
    assert!(
        nvit(&world, npc_a).cur_hp < 5000.0,
        "nuke landed on monster A"
    );
    assert_eq!(nvit(&world, npc_b).cur_hp, 5000.0, "monster B untouched");
}

/// Same as `retarget_mid_walk_keeps_cast_intent`, but the new target is far
/// away (out of the skill's cast range) — the reported live repro: the switch
/// must still not drop the walk-to-cast, and the nuke still lands on A.
#[test]
fn retarget_mid_walk_to_far_target_keeps_cast_intent() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_a = NPC_OID + 62;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_a, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "walk-to-cast started"
    );

    // Walk a couple of ticks, then switch to monster B, far off to the side
    // (well beyond castRange 600 from the walking player).
    advance_world(&mut world, 2);
    let npc_b = NPC_OID + 63;
    let (npc, extra) = model::npc::Npc::for_test(npc_b, 40001, 700, 1500, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_b);
    world.objects.spawn(npc_b, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_b, cs);
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    handle_action(&mut world, 1, &action_body(npc_b, 0));
    drain(&mut a_rx);

    assert!(
        world.objects.has_component::<Intent>(&3001),
        "re-target must not drop the cast intent"
    );
    assert_eq!(
        world.objects.get_component::<TargetRef>(&3001).unwrap().0,
        Some(npc_b),
        "target switched to B"
    );
    advance_world(&mut world, 60);
    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "cast fires at the snapshotted target after the walk"
    );
    assert!(
        nvit(&world, npc_a).cur_hp < 5000.0,
        "nuke landed on monster A"
    );
    assert_eq!(nvit(&world, npc_b).cur_hp, 5000.0, "monster B untouched");
}

/// Off-axis approach where the reach-boundary point rounds to integer
/// coordinates just *outside* reach: from (0,0) to a monster at (500,500)
/// (distance ~707.1, reach 619) the exact-boundary destination rounds to
/// (62,62), which is ~619.4 from the target. Without Java `moveToLocation`'s
/// "move a bit closer" inset (`distance -= (offset - 5)`) the chase wedges
/// in an arrive/re-path loop there and the cast never fires.
#[test]
fn walk_to_cast_boundary_rounding_still_casts() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 64;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 500, 500, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "walk-to-cast started"
    );

    // ~93 units to walk at run speed — in range well within 20 ticks.
    advance_world(&mut world, 20);
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "cast starts on arrival despite boundary rounding"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "the walk-to-cast intent is consumed"
    );
    let packets = drain(&mut a_rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "the cast fires"
    );
}

/// The walk-to-cast target dying mid-walk does not drop the intention:
/// `checkTargetLost` only drops a lost target, so the walk goes on (the
/// arrival's `doCast` refuses it — round 37's tail tests).
#[test]
fn walk_to_cast_target_death_keeps_the_walk() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 11;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(world.objects.has_component::<Intent>(&3001));

    world
        .objects
        .get_component_mut::<Vitals>(&npc_oid)
        .unwrap()
        .dead = true;
    advance_world(&mut world, 1);
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "a dead target does not end the walk-to-cast"
    );
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// A monster with random walk disabled stays put when idle: the roll is never
/// even reached, so it never starts a wander.
#[test]
fn idle_monster_without_random_walk_stays_put() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    // 40001 already has random_walk = false in the base test template.
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 0, 0, 0, 5000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    drain(&mut a_rx);

    // Even if a 0 were queued, the random_walk gate short-circuits before it.
    world.force_rolls([0, 0, 0]);
    ai::npc_ai_tick(&mut world);

    assert!(
        !world.objects.has_component::<Movement>(&npc_oid),
        "a non-wandering mob never moves while idle"
    );
    let packets = drain(&mut a_rx);
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_LOCATION),
        "no wander broadcast"
    );
}

/// **The client reports it walked into a wall.** `CannotMoveAnymore` (0x47)
/// drops the server-side walk, plants the player where the client says it
/// stopped, and tells everyone (including the mover — Java's
/// `broadcastPacket` on `StopMove` from `clientStopMoving`) to stop the
/// animation. That is a walk under an attack intention, which survives; a
/// MOVE_TO or CAST walk goes IDLE first and stops at the server's position
/// (`round36_backlog_tail_tests`).
#[test]
fn a_client_stuck_report_stops_the_walk_where_it_says() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    for oid in [3001, 3002] {
        let sp = world.objects.get_component_mut::<Speeds>(&oid).unwrap();
        sp.run_spd = 100.0;
        sp.running = true;
    }

    handle_move_to_location(&mut world, 1, &move_body((5000, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&3001), "walking");
    world.objects.add_components(
        &3001,
        Intent(model::PlayerIntent::Attack {
            target_object_id: 3002,
        }),
    );
    drain(&mut a_rx);
    drain(&mut b_rx);

    // The client got 300 units along and hit geometry.
    let mut w = PacketWriter::new();
    for v in [300, 0, 0, 16384] {
        w.write_i32(v);
    }
    let mut body = vec![cp::opcodes::CANNOT_MOVE_ANYMORE];
    body.extend_from_slice(&w.into_bytes());
    on_packet(&mut world, 1, body);

    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "the walk is dropped, not resumed toward 5000"
    );
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "the attack intention survives"
    );
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z, pos.heading),
        (300, 0, 0, 16384),
        "the player lands where the client reported"
    );

    // Both the mover and the onlooker see the stop.
    for (who, rx) in [("mover", &mut a_rx), ("onlooker", &mut b_rx)] {
        let stop = drain(rx)
            .into_iter()
            .find(|p| p[0] == server_packets::opcodes::STOP_MOVE)
            .unwrap_or_else(|| panic!("{who} is told to stop"));
        assert_eq!(
            i32::from_le_bytes([stop[1], stop[2], stop[3], stop[4]]),
            3001
        );
        assert_eq!(
            i32::from_le_bytes([stop[5], stop[6], stop[7], stop[8]]),
            300,
            "…at the reported spot"
        );
    }

    // The walk really is over: ticking does not creep toward the old target.
    advance_ticks(&mut world, 5);
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    assert_eq!(pos.x, 300, "no drift after the stop");
}

/// **A move click onto the spot the client stands on stops the walk.**
/// `MoveToLocation` with target == origin is `player.stopMove(getLocation())`:
/// the server-side walk ends and `StopMove` is broadcast, onlookers included.
#[test]
fn a_move_click_onto_the_origin_stops_the_walk_for_everyone() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    for oid in [3001, 3002] {
        let sp = world.objects.get_component_mut::<Speeds>(&oid).unwrap();
        sp.run_spd = 100.0;
        sp.running = true;
    }
    handle_move_to_location(&mut world, 1, &move_body((5000, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&3001), "walking");
    drain(&mut a_rx);
    drain(&mut b_rx);

    handle_move_to_location(&mut world, 1, &move_body((0, 0, 0), (0, 0, 0), 1));

    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "the walk is over"
    );
    assert!(has_opcode(
        &drain(&mut a_rx),
        server_packets::opcodes::STOP_MOVE
    ));
    assert!(
        has_opcode(&drain(&mut b_rx), server_packets::opcodes::STOP_MOVE),
        "onlookers see the stop too"
    );
}

/// **A stuck report from a player standing still moves nothing.**
/// `clientStopMoving` stops only a creature that `isMoving()`; without that
/// guard a hand-built `CannotMoveAnymore` placed its sender anywhere it named.
#[test]
fn a_stuck_report_while_standing_still_places_nobody() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);

    let mut w = PacketWriter::new();
    for v in [40_000, 40_000, 0, 16384] {
        w.write_i32(v);
    }
    let mut body = vec![cp::opcodes::CANNOT_MOVE_ANYMORE];
    body.extend_from_slice(&w.into_bytes());
    on_packet(&mut world, 1, body);

    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    assert_eq!((pos.x, pos.y), (0, 0), "the player stays where it stood");
    assert!(
        !has_opcode(&drain(&mut a_rx), server_packets::opcodes::STOP_MOVE),
        "no StopMove for the mover"
    );
    assert!(
        !has_opcode(&drain(&mut b_rx), server_packets::opcodes::STOP_MOVE),
        "nor for the onlooker"
    );
}

// ---------------------------------------------------------------------------
// Sitting (G29 sweep) — `sitDown`/`standUp` + the SitStand player action
// ---------------------------------------------------------------------------

fn sit_action_body(action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(action_id);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_u8(0);
    w.into_bytes()
}

/// **Sitting is two-phase, and the phases are different predicates.** Sitting
/// down flips the flag at once but blocks actions for the 2.5 s animation;
/// standing up broadcasts first and only clears the flag when the animation
/// ends. A port that collapsed either into one step would let a player act
/// mid-animation, or stand instantly.
#[test]
fn sitting_down_and_standing_up_each_take_an_animation() {
    let (mut world, ..) = cast_test_world();
    // `RequestActionUse` dispatches through `ActionData.xml`'s handler table,
    // and the fixture world ships an empty one — without the row the packet
    // finds no handler and the assertions below would pass against a player
    // who never sat down.
    world
        .data
        .action_data
        .insert_row_for_test(actions::action::SIT_STAND, "SitStand", 0);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);
    let seated = |w: &World| crate::game_loop::character::sit_stand::is_sitting(w, 3001);
    let blocked = |w: &World| abnormal::is_blocked_from_actions(w, 3001);

    actions::handle_request_action_use(&mut world, 1, &sit_action_body(0));
    assert!(seated(&world), "seated the instant the toggle is used");
    assert!(blocked(&world), "…and blocked while the animation plays");
    let wt = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CHANGE_WAIT_TYPE)
        .expect("ChangeWaitType broadcast");
    assert_eq!(
        i32::from_le_bytes([wt[5], wt[6], wt[7], wt[8]]),
        0,
        "WT_SITTING"
    );

    advance_ticks(&mut world, 26); // past 2.5 s
    assert!(seated(&world), "still seated after the animation");
    assert!(!blocked(&world), "but free to act again");

    // Stand: the flag survives until the stand animation finishes.
    actions::handle_request_action_use(&mut world, 1, &sit_action_body(0));
    assert!(
        seated(&world),
        "standing up is not instant — the flag holds through the animation"
    );
    advance_ticks(&mut world, 26);
    assert!(!seated(&world), "on their feet");
}

/// **A targeted throne is sat on with `ChairSit`.** `SitStand.useSit` takes
/// the chair branch for a type-1 static object within 150 units: `ChairSit`
/// to the sitter, `sitDown()`, then the same packet broadcast with self
/// included — the sitter gets it twice, onlookers once.
#[test]
fn sitting_with_a_throne_targeted_sends_chair_sit() {
    let (mut world, ..) = cast_test_world();
    world
        .data
        .action_data
        .insert_row_for_test(actions::action::SIT_STAND, "SitStand", 0);
    const THRONE_OID: i32 = 50_010;
    const THRONE_ID: i32 = 19_210_010;
    world
        .data
        .static_object_data
        .objects
        .push(data::static_object_data::StaticObjectTemplate {
            id: THRONE_ID,
            name: "gludio_castle_throne".into(),
            kind: 1,
            texture: String::new(),
            map: (0, 0),
            x: 100,
            y: 0,
            z: 0,
        });
    world.objects.spawn(
        THRONE_OID,
        (
            data::model::static_object::StaticObj {
                object_id: THRONE_OID,
                static_id: THRONE_ID,
                mesh: 0,
            },
            Position {
                x: 100,
                y: 0,
                z: 0,
                heading: 0,
            },
        ),
    );
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 50, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&3001)
        .unwrap()
        .0 = Some(THRONE_OID);
    drain(&mut rx);
    drain(&mut b_rx);

    actions::handle_request_action_use(&mut world, 1, &sit_action_body(0));

    assert!(crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
    let mine: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::CHAIR_SIT)
        .collect();
    assert_eq!(mine.len(), 2, "sent, then broadcast with self included");
    assert_eq!(
        i32::from_le_bytes([mine[0][1], mine[0][2], mine[0][3], mine[0][4]]),
        3001
    );
    assert_eq!(
        i32::from_le_bytes([mine[0][5], mine[0][6], mine[0][7], mine[0][8]]),
        THRONE_ID,
        "the throne's template id, not its object id"
    );
    assert!(has_opcode(
        &drain(&mut b_rx),
        server_packets::opcodes::CHAIR_SIT
    ));
}

/// **Sitting down keeps the selection.** `PlayerAI.onIntentionRest` calls
/// `setTarget(null)`, but that is `AbstractAI.setTarget` — the AI's own
/// attack/cast target — not the player's selection. The port used to drop the
/// selection and broadcast `TargetUnselected`, so the target ring vanished
/// every time a player sat.
#[test]
fn sitting_down_keeps_the_selected_target() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_eq!(
        crate::game_loop::combat::target::current(&world, 3001),
        Some(3002),
        "selected before sitting"
    );
    drain(&mut rx);

    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert_eq!(
        crate::game_loop::combat::target::current(&world, 3001),
        Some(3002),
        "still selected once seated"
    );
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED),
        "no TargetUnselected"
    );
}

/// **The seated regen bonus is the point of sitting**: `MoveType::Sitting`
/// wins over standing, and a regen tick restores 1.5 / 1.1 times as much HP.
#[test]
fn sitting_selects_the_seated_regen_multiplier() {
    use crate::game_loop::stats::regen::{move_type_of, run_regen_tick};
    use data::model::stats::MoveType;
    let (mut world, ..) = cast_test_world();
    // The fixture's template regenerates nothing.
    let mut t = world.data.player_templates.get(0).unwrap().clone();
    t.hp_regen_table = vec![10.0; 90];
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let hp_gain = |world: &mut World| {
        world
            .objects
            .get_component_mut::<Vitals>(&3001)
            .unwrap()
            .cur_hp = 1.0;
        run_regen_tick(world);
        hp_of(world, 3001) - 1.0
    };

    assert_eq!(move_type_of(&world, 3001), MoveType::Standing);
    let standing = hp_gain(&mut world);
    assert!(standing > 0.0, "the fixture regenerates");

    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    assert_eq!(
        move_type_of(&world, 3001),
        MoveType::Sitting,
        "the seated branch wins"
    );
    let seated = hp_gain(&mut world);
    assert!(
        (seated / standing - 1.5 / 1.1).abs() < 1e-6,
        "standing {standing}, seated {seated}"
    );
}

/// **You cannot sit-tank.** Java's `PlayerStatus.reduceHp` stands a seated
/// victim up on any hit — and takes their shop down with them.
#[test]
fn taking_a_hit_stands_a_seated_player_up() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, 3002, 60, 0);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&3001) {
        v.cur_hp = 500.0;
    }
    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));

    combat::player_receive_damage(&mut world, 3001, 3002, 50.0);
    // The stand-up is scheduled, as any other is.
    advance_ticks(&mut world, 26);
    assert!(
        !crate::game_loop::character::sit_stand::is_sitting(&world, 3001),
        "a hit puts them back on their feet"
    );
}

/// A shopkeeper stays seated while their store is open — Java's `standUp`
/// refuses outright for `isInStoreMode()`, which is what keeps a vendor sitting
/// behind their wares.
#[test]
fn a_shopkeeper_cannot_stand_while_the_store_is_open() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .store_type = 1;

    crate::game_loop::character::sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(
        crate::game_loop::character::sit_stand::is_sitting(&world, 3001),
        "the store keeps them seated"
    );

    // Close the store and they can get up.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .store_type = 0;
    crate::game_loop::character::sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(!crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
}

/// **The seated *state* is what refuses actions, not the sit animation.** The
/// `SitBlock` that `sitDown` raises covers 2.5 s and then lapses while the
/// character stays in the chair — so every gate that reads only
/// `hasBlockActions()` goes quiet after two and a half seconds. Java refuses on
/// the seat itself, in three separate places: `Player.useMagic`'s
/// `_waitTypeSitting` branch (SM 31), `CreatureAI.onIntentionAttack`'s
/// `Intention.REST` branch (`clientActionFailed`), and
/// `CreatureAI.onIntentionMoveTo`'s `AI_INTENTION_REST` branch
/// (`clientActionFailed`). Without them a player who sat down mid-fight kept
/// casting, swinging and running from the chair.
#[test]
fn a_seated_player_cannot_cast_attack_or_move_once_the_animation_lapses() {
    use data::model::components::combat::Intent;
    use data::model::components::space::Movement;

    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    let npc_oid = NPC_OID + 22;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 100_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26); // past the 2.5 s sit animation
    assert!(crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
    assert!(
        !abnormal::is_blocked_from_actions(&world, 3001),
        "the animation block has lapsed — only the seated state is left to say no"
    );
    drain(&mut rx);
    drain(&mut b_rx);

    // Cast: SM 31, and nothing starts.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING
        ),
        "told to get up first"
    );
    assert!(
        !world.objects.has_component::<Casting>(&3001),
        "no cast from the chair"
    );

    // Attack: `onIntentionAttack`'s REST branch answers ActionFailed. The
    // target is selected first: a request on an unselected target only
    // selects it (`target.onAction`).
    set_target(&mut world, 1, 3001, Some(npc_oid));
    drain(&mut rx);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "no attack intent from the chair"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "the attack click is answered with ActionFailed"
    );

    // Move: ActionFailed, no movement, no drift.
    drain(&mut rx);
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert_eq!(
        drain(&mut rx).first().map(|p| p[0]),
        Some(server_packets::opcodes::ACTION_FAIL),
        "the click is answered with ActionFailed and nothing else"
    );
    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "no move started"
    );
    advance_world(&mut world, 5);
    assert_eq!(
        world.objects.get_component::<Position>(&3001).unwrap().x,
        0,
        "and no drift"
    );

    // Positive control: on their feet again, the very same clicks work.
    crate::game_loop::character::sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(!crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "standing, the cast goes through"
    );
}

/// **Sitting down must not cancel the combat stance — only the swing.** Java's
/// `sitDown` calls `breakAttack()` → `abortAttack()`, which ends the current
/// swing and nothing else; the 15 s stance lives in a separate
/// `AttackStanceTaskManager` map that sitting never touches, so it expires on
/// its own schedule and broadcasts `AutoAttackStop`.
///
/// The port used to drop the whole `AttackState` component here, and that
/// component carries `stance_until_tick` — so a player who sat down while in
/// stance left the stance sweep for good: `AutoAttackStop` never went out (the
/// client held the sword drawn forever) and `refresh_attack_stance`'s `if let
/// Some` write silently no-opped from then on, so no later fight could put them
/// back in stance either.
#[test]
fn sitting_down_keeps_the_combat_stance_ticking_toward_its_own_expiry() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 23;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 100_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    // A struck monster thinks in the blow and swings back; every hit it lands
    // re-arms the stance, which this test must not be measuring.
    world
        .objects
        .add_components(&npc_oid, model::components::combat::CoreAiDisabled);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(
        combat::has_attack_stance(&world, 3001),
        "swinging draws the sword"
    );

    // Sit mid-fight: the swing is cut, the stance is not.
    world.objects.remove_component::<Casting>(&3001);
    if let Some(st) = world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&3001)
    {
        st.attack_end_tick = 0; // let the sit request past `isAttackingNow()`
    }
    crate::game_loop::character::sit_stand::sit_down(&mut world, 3001);
    assert!(crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
    assert!(
        combat::has_attack_stance(&world, 3001),
        "sitting does not sheathe the sword — Java's breakAttack only ends the swing"
    );
    drain(&mut rx);

    // …and it still runs out on its own, 15 s after the last swing. Advance
    // with the timer-only helper and drive the stance sweep by hand: under the
    // full world tick the monster swings back, and every hit it lands re-arms
    // the stance (and stands its victim up) — which is precisely the state this
    // assertion must not be measuring.
    advance_ticks(&mut world, combat::COMBAT_STANCE_TICKS + 1);
    combat::stance_tick(&mut world);
    assert!(
        !combat::has_attack_stance(&world, 3001),
        "the stance expires on schedule instead of hanging forever"
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::AUTO_ATTACK_STOP),
        "and the client is told to sheathe it"
    );
}

/// "Demonic mode" (`//instant_move`): the armed GM's next click teleports
/// instead of walking, and the latch is spent — the click after it walks
/// normally again (Java `MoveToLocation`'s `case DEMONIC`, which ends
/// with `setTeleMode(NORMAL)`).
#[test]
fn demonic_tele_mode_teleports_the_click_and_disarms() {
    use data::enums::AdminTeleportType;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4101, 1000, 1000, 0);
    world
        .objects
        .get_component_mut::<Player>(&4101)
        .unwrap()
        .tele_mode = AdminTeleportType::Demonic;
    drain(&mut rx);

    handle_move_to_location(
        &mut world,
        1,
        &move_body((1500, 1000, 0), (1000, 1000, 0), 1),
    );

    let pos = *world.objects.get_component::<Position>(&4101).unwrap();
    assert_eq!((pos.x, pos.y), (1500, 1000), "warped to the click");
    assert!(
        !world.objects.has_component::<Movement>(&4101),
        "a teleport, not a walk"
    );
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "TeleportToLocation went out"
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "Java answers the consumed click with ActionFailed"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&4101)
            .unwrap()
            .tele_mode,
        AdminTeleportType::Normal,
        "one-shot latch"
    );

    // Disarmed: the next click is an ordinary walk.
    world
        .objects
        .get_component_mut::<Player>(&4101)
        .unwrap()
        .teleporting = false;
    handle_move_to_location(
        &mut world,
        1,
        &move_body((1700, 1000, 0), (1500, 1000, 0), 1),
    );
    assert!(
        world.objects.has_component::<Movement>(&4101),
        "back to walking"
    );
}

/// "Charge mode" (`//teleto charge`): the click slides the GM there with the
/// charge flourish (skill 30012) and — unlike the other two modes — leaves the
/// latch armed, because Java's `case CHARGE` never calls `setTeleMode(NORMAL)`.
#[test]
fn charge_tele_mode_slides_with_the_flourish_and_stays_armed() {
    use data::enums::AdminTeleportType;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4102, 1000, 1000, 0);
    world
        .objects
        .get_component_mut::<Player>(&4102)
        .unwrap()
        .tele_mode = AdminTeleportType::Charge;
    drain(&mut rx);

    handle_move_to_location(
        &mut world,
        1,
        &move_body((1600, 1000, 0), (1000, 1000, 0), 1),
    );

    let pos = *world.objects.get_component::<Position>(&4102).unwrap();
    assert_eq!((pos.x, pos.y), (1600, 1000), "slid to the click");
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::FLY_TO_LOCATION),
        "the charge fly"
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "skill 30012's cast"
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_LAUNCHED),
        "…and its launch"
    );
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "a slide, not a teleport — no loading screen"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&4102)
            .unwrap()
            .tele_mode,
        AdminTeleportType::Charge,
        "charge mode is sticky until //teleto end"
    );
}

/// "Sayune mode" (`//teleto sayune`): the GM gets `ExFlyMove` (the jump
/// itself), lands at the click without a loading screen, the players around
/// get `ExFlyMoveBroadcast`, and the latch is spent. No `FlyToLocation` — that
/// would arm the blink guard, which Java's Sayune hop does not.
#[test]
fn sayune_tele_mode_jumps_and_disarms() {
    use data::enums::AdminTeleportType;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4103, 1000, 1000, 0);
    let mut onlooker_rx = ingame_player(&mut world, 2, 4105, 1100, 1000, 0);
    world
        .objects
        .get_component_mut::<Player>(&4103)
        .unwrap()
        .tele_mode = AdminTeleportType::Sayune;
    drain(&mut rx);
    drain(&mut onlooker_rx);

    handle_move_to_location(
        &mut world,
        1,
        &move_body((1400, 1000, 0), (1000, 1000, 0), 1),
    );

    let pos = *world.objects.get_component::<Position>(&4103).unwrap();
    assert_eq!((pos.x, pos.y), (1400, 1000));
    let jump = server_packets::ex_fly_move(
        4103,
        server_packets::SAYUNE_ONE_WAY_LOC,
        -1,
        &[(-1, 1400, 1000, 0)],
    );
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| p[..] == jump[..]), "the GM jumps");
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::FLY_TO_LOCATION
                || p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "no slide and no charge flourish"
    );
    let seen = server_packets::ex_fly_move_broadcast(
        4103,
        server_packets::SAYUNE_ONE_WAY_LOC,
        -1,
        (1400, 1000, 0),
        (1400, 1000, 0),
    );
    assert!(
        drain(&mut onlooker_rx).iter().any(|p| p[..] == seen[..]),
        "the onlooker sees the jump"
    );
    let gm = world.objects.get_component::<Player>(&4103).unwrap();
    assert_eq!(gm.tele_mode, AdminTeleportType::Normal, "one-shot latch");
    assert!(!gm.blink_active);
}

/// Java arms `blinkActive` inside the `FlyToLocation` constructor and
/// `ValidatePosition` spends it on its out-of-sync branch: right after a slide
/// the client is still reporting the pre-slide spot, and adopting that report
/// would undo the slide. The first stale report is swallowed; a later one is
/// honoured as usual.
#[test]
fn a_slide_survives_the_clients_stale_position_report() {
    use data::enums::AdminTeleportType;
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4104, 1000, 1000, 0);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4104).unwrap();
        speeds.run_spd = 120.0;
        speeds.running = true;
    }
    world
        .objects
        .get_component_mut::<Player>(&4104)
        .unwrap()
        .tele_mode = AdminTeleportType::Charge;
    handle_move_to_location(
        &mut world,
        1,
        &move_body((1400, 1000, 0), (1000, 1000, 0), 1),
    );
    assert!(
        world
            .objects
            .get_component::<Player>(&4104)
            .unwrap()
            .blink_active,
        "the fly armed the blink guard"
    );
    drain(&mut rx);

    // The in-flight report from the old spot: swallowed, position kept.
    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    assert_eq!(
        world.objects.get_component::<Position>(&4104).unwrap().x,
        1400,
        "the slide stands"
    );
    // Java clears the guard 100 ms (one tick) after the swallowed report.
    assert!(
        world
            .objects
            .get_component::<Player>(&4104)
            .unwrap()
            .blink_active,
        "the guard stays up until its 100 ms task"
    );
    advance_ticks(&mut world, 1);
    assert!(
        !world
            .objects
            .get_component::<Player>(&4104)
            .unwrap()
            .blink_active,
        "guard spent"
    );

    // Guard spent: a genuine desync snaps the server to the client again.
    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    assert_eq!(
        world.objects.get_component::<Position>(&4104).unwrap().x,
        1000,
        "ordinary out-of-sync handling is back"
    );
}

/// A walker who runs from (0, 0) towards (2000, 0) at speed 100, with a door
/// or fence across the way at x 1000.
fn walker_towards_x_1000(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_player(world, 1, 4001, 0, 0, 0);
    let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
    speeds.run_spd = 100.0;
    speeds.running = true;
    handle_move_to_location(world, 1, &move_body((2000, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&4001));
    drain(&mut rx);
    rx
}

/// Walks the world until the walker stops, and says where.
fn walk_until_stopped(world: &mut World) -> i32 {
    for _ in 0..300 {
        if !world.objects.has_component::<Movement>(&4001) {
            break;
        }
        advance_world(world, 1);
    }
    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "still walking"
    );
    world.objects.get_component::<Position>(&4001).unwrap().x
}

/// `Creature.updatePosition`: a door that shuts while a player walks towards
/// it stops them in front of it, and the world sees them stop.
#[test]
fn a_door_that_shuts_on_the_way_stops_the_walker() {
    let (mut world, ..) = test_world();
    std::sync::Arc::get_mut(&mut world.geo)
        .unwrap()
        .doors
        .register(
            1,
            [995, 1005, 1005, 995],
            [-300, -300, 300, 300],
            -100,
            300,
            true,
        );
    let mut rx = walker_towards_x_1000(&mut world);
    advance_world(&mut world, 20);
    world.geo.doors.set_open(1, false);
    let x = walk_until_stopped(&mut world);
    assert!((900..995).contains(&x), "stopped short of the door: {x}");
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::STOP_MOVE),
        "StopMove"
    );
}

/// The same for a fence, and an open door lets the walker through.
#[test]
fn a_fence_put_up_on_the_way_stops_the_walker_and_an_open_door_does_not() {
    let (mut world, ..) = test_world();
    let _rx = walker_towards_x_1000(&mut world);
    world.geo.fences.close(geo::fences::FenceShape {
        object_id: 9,
        instance: 0,
        min: (1000, -300),
        max: (1100, 300),
        z: 0,
    });
    let x = walk_until_stopped(&mut world);
    assert!((900..1000).contains(&x), "stopped short of the fence: {x}");

    world.geo.fences.open(9);
    std::sync::Arc::get_mut(&mut world.geo)
        .unwrap()
        .doors
        .register(
            1,
            [1495, 1505, 1505, 1495],
            [-300, -300, 300, 300],
            -100,
            300,
            true,
        );
    handle_move_to_location(&mut world, 1, &move_body((2000, 0, 0), (x, 0, 0), 1));
    assert_eq!(
        walk_until_stopped(&mut world),
        2000,
        "through the open door"
    );
}

fn shut_door_at_x_1000(world: &mut World) {
    std::sync::Arc::get_mut(&mut world.geo)
        .unwrap()
        .doors
        .register(
            1,
            [995, 1005, 1005, 995],
            [-300, -300, 300, 300],
            -100,
            300,
            false,
        );
}

fn runner(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, 4001, 0, 0, 0);
    let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
    speeds.run_spd = 100.0;
    speeds.running = true;
    rx
}

/// `MoveToLocation` with `_movementMode` 0 and `Creature.updatePosition`'s
/// keyboard branch: the walk takes no geodata on the way in, and the wall
/// ahead sends the walker back to where the server last agreed they stood.
#[test]
fn a_keyboard_walk_into_a_door_goes_back_to_the_last_server_position() {
    let (mut world, ..) = test_world();
    shut_door_at_x_1000(&mut world);
    let _rx = runner(&mut world);
    handle_move_to_location(&mut world, 1, &move_body((2000, 0, 0), (0, 0, 0), 0));
    let m = world.objects.get_component::<Movement>(&4001).unwrap();
    assert_eq!(m.0.dest_x, 2000, "not cut short at the door");
    assert!(
        world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .cursor_key_movement
    );
    assert_eq!(walk_until_stopped(&mut world), 0, "back at the start");
    assert!(
        !world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .cursor_key_movement
    );
}

/// F269: a keyboard walk that arrives leaves no keyboard mark behind for the
/// next walk or chase.
#[test]
fn a_keyboard_walk_that_arrives_is_over() {
    let (mut world, ..) = test_world();
    let _rx = runner(&mut world);
    handle_move_to_location(&mut world, 1, &move_body((300, 0, 0), (0, 0, 0), 0));
    assert_eq!(walk_until_stopped(&mut world), 300);
    assert!(
        !world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .cursor_key_movement
    );
}

/// `SitStand.onAction`: used on the move, the sit waits for the arrival and
/// nothing goes out at the click; a new move order drops the parked sit.
#[test]
fn sitting_on_the_move_waits_for_the_arrival() {
    use crate::game_loop::character::sit_stand;
    let (mut world, ..) = test_world();
    let mut rx = runner(&mut world);
    handle_move_to_location(&mut world, 1, &move_body((300, 0, 0), (0, 0, 0), 0));
    drain(&mut rx);
    sit_stand::handle_sit_stand(&mut world, 4001);
    assert!(!sit_stand::is_sitting(&world, 4001), "still running");
    assert!(world.objects.has_component::<Movement>(&4001));
    assert!(drain(&mut rx).is_empty(), "the click sends nothing");
    assert_eq!(walk_until_stopped(&mut world), 300, "the walk is finished");
    assert!(sit_stand::is_sitting(&world, 4001), "seated on arrival");

    // A second walk with the sit parked, then a new order: no sit.
    let (mut world, ..) = test_world();
    let _rx = runner(&mut world);
    handle_move_to_location(&mut world, 1, &move_body((300, 0, 0), (0, 0, 0), 0));
    sit_stand::handle_sit_stand(&mut world, 4001);
    handle_move_to_location(&mut world, 1, &move_body((200, 0, 0), (0, 0, 0), 0));
    walk_until_stopped(&mut world);
    assert!(
        !sit_stand::is_sitting(&world, 4001),
        "the new order dropped it"
    );
}

/// `KeyboardMovement = False`: a keyboard order is dropped without a word.
#[test]
fn keyboard_walking_can_be_turned_off() {
    let (mut world, ..) = test_world();
    world.cfg.character.keyboard_movement = false;
    let mut rx = runner(&mut world);
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 0));
    assert!(!world.objects.has_component::<Movement>(&4001));
    assert!(drain(&mut rx).is_empty());
}

/// "Check for possible door logout and move over exploit": a player found
/// on the far side of a shut door from the last server position is put back
/// there, and the order refused.
#[test]
fn a_player_past_a_shut_door_is_put_back_on_the_next_order() {
    let (mut world, ..) = test_world();
    shut_door_at_x_1000(&mut world);
    let mut rx = runner(&mut world);
    crate::game_loop::space::position::set_position(&mut world, 4001, (1200, 0, 0));
    handle_move_to_location(&mut world, 1, &move_body((1500, 0, 0), (1200, 0, 0), 1));
    assert!(!world.objects.has_component::<Movement>(&4001));
    let p = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!((p.x, p.y, p.z), (0, 0, 0));
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::STOP_MOVE)
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
}

/// `ValidatePosition` keeps the last server position up to date as long as
/// no shut door lies between it and the client's report.
#[test]
fn validate_position_moves_the_last_server_position_up_to_a_shut_door() {
    let (mut world, ..) = test_world();
    shut_door_at_x_1000(&mut world);
    let _rx = runner(&mut world);
    let last = |w: &World| {
        w.objects
            .get_component::<Player>(&4001)
            .unwrap()
            .last_server_position
    };
    crate::game_loop::space::position::set_position(&mut world, 4001, (900, 0, 0));
    crate::game_loop::space::position::requests::handle_validate_position(
        &mut world,
        1,
        &validate_position_body(900, 0, 0, 0),
    );
    assert_eq!(last(&world), (900, 0, 0));
    crate::game_loop::space::position::requests::handle_validate_position(
        &mut world,
        1,
        &validate_position_body(1100, 0, 0, 0),
    );
    assert_eq!(last(&world), (900, 0, 0), "not across the door");
}

/// A flying form flies: the Aura Bird's rider is `isFlying`. (Only in
/// Gracia: `Creature.transform` refuses a flying form east of
/// `GRACIA_MAX_X`.)
#[test]
fn a_flying_transform_flies() {
    let (mut world, ..) = test_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let _rx = runner(&mut world);
    crate::game_loop::space::position::set_position(&mut world, 4001, (-170_000, 0, 0));
    crate::game_loop::admin::transforms::apply_transform_state(&mut world, 4001, 8, false);
    assert!(
        world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .is_flying()
    );
    crate::game_loop::admin::transforms::remove_transform_state(&mut world, 4001);
    assert!(
        !world
            .objects
            .get_component::<Player>(&4001)
            .unwrap()
            .is_flying()
    );
}

/// `MoveToLocation`: "Check if target location is obstructed." A click into
/// a cell no side of which is open is refused.
#[test]
fn a_click_into_solid_ground_is_refused() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 120, 8, 0);
    handle_move_to_location(&mut world, 1, &move_body((168, 8, 0), (120, 8, 0), 1));
    assert!(!world.objects.has_component::<Movement>(&4001));
    assert_eq!(drain(&mut rx)[0][0], server_packets::opcodes::ACTION_FAIL);
}

/// `CreatureAI.onActionArrived` forces `revalidateZone(true)`: an 80-unit
/// walk across a peace border (under the 100-unit filter the per-tick
/// revalidate uses) still lands the player in the zone.
#[test]
fn arriving_revalidates_the_zone() {
    use data::model::components::space::ZoneFlags;
    use data::zone_data::ZoneKind;
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::Peace, 50, 1000, -1000, 1000);
    let _rx = ingame_player(&mut world, 1, 4001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Speeds>(&4001)
        .unwrap()
        .run_spd = 100.0;
    zones::revalidate_zone(&mut world, 4001, true);
    let peace = |world: &World| {
        world
            .objects
            .get_component::<ZoneFlags>(&4001)
            .unwrap()
            .mask
            & ZoneKind::Peace.bit()
            != 0
    };
    assert!(!peace(&world), "starts outside");

    handle_move_to_location(&mut world, 1, &move_body((80, 0, 0), (0, 0, 0), 1));
    advance_world(&mut world, 30);
    assert!(!world.objects.has_component::<Movement>(&4001), "arrived");
    assert!(peace(&world), "the arrival revalidated the zone");
}

/// `CreatureAI.onIntentionAttack`: an attack click while casting is refused
/// with `ActionFailed` and is **not** kept for after the cast —
/// `PlayerAI.changeIntention` saves the running intention only when the new
/// one is CAST, and the attack checks `isCastingNow()` before it gets there.
#[test]
fn an_attack_click_during_a_cast_is_refused_not_kept() {
    use data::model::components::combat::Intent;

    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    let npc_oid = NPC_OID + 24;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 100_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
    // The monster is selected mid-cast: a request on an unselected target
    // would only select it (`target.onAction`).
    set_target(&mut world, 1, 3001, Some(npc_oid));
    drain(&mut rx);

    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "refused with ActionFailed"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "no attack parked behind the cast"
    );
}

/// `PlayableAI.onIntentionAttack`'s cursed-weapon pair: a character at level
/// 20 or below cannot attack a cursed-weapon wielder (and the other way
/// round) — INCORRECT_TARGET, no attack.
#[test]
fn a_low_level_player_cannot_attack_a_cursed_weapon_wielder() {
    use data::model::components::combat::Intent;

    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    world
        .objects
        .get_component_mut::<model::Player>(&3001)
        .unwrap()
        .level = 20;
    world
        .objects
        .get_component_mut::<model::Player>(&3002)
        .unwrap()
        .cursed_weapon_equipped_id = 8190;
    // Selected first: the request on a selected target is the forced attack.
    set_target(&mut world, 1, 3001, Some(3002));
    drain(&mut rx);

    handle_attack_request(&mut world, 1, &attack_request_body(3002));
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET
        ),
        "refused as an incorrect target"
    );
    assert!(!world.objects.has_component::<Intent>(&3001));

    // At 21 the attacker is past the protection.
    world
        .objects
        .get_component_mut::<model::Player>(&3001)
        .unwrap()
        .level = 21;
    assert!(!crate::game_loop::combat::pvp::cursed_weapon_blocks(
        &world, 3001, 3002, false
    ));
    // The cast check refuses a wielder's target when either side is at 20.
    world
        .objects
        .get_component_mut::<model::Player>(&3002)
        .unwrap()
        .level = 20;
    assert!(crate::game_loop::combat::pvp::cursed_weapon_blocks(
        &world, 3001, 3002, true
    ));
}
