use super::cast_intention_tests::assert_the_walk_became_a_cast;
use super::npc_tests::{casting_at_another, next_packet, select};
use super::*;
use crate::game_loop::character::sit_stand;
use crate::game_loop::client::actions;
use crate::game_loop::combat::death;
use data::enums::AdminTeleportType;

#[track_caller]
fn assert_click_saved(world: &World, rx: &mut UnboundedReceiver<bytes::Bytes>, what: &str) {
    use data::model::components::combat::QueuedAction;
    next_packet(rx, server_packets::opcodes::ACTION_FAIL);
    assert!(!world.objects.has_component::<Movement>(&3001), "{what}");
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::Move { .. })
    ));
}

#[test]
fn move_click_during_cast_is_queued_and_replayed_when_cast_stops() {
    use data::model::components::combat::QueuedAction;

    let (mut world, [mut a_rx, mut b_rx]) = casting_at_another();

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert_click_saved(&world, &mut a_rx, "no move yet");
    assert!(a_rx.try_recv().is_err(), "nothing else while the cast runs");
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "the cast is not aborted"
    );

    advance_ticks(&mut world, 45);
    assert!(!world.objects.has_component::<Casting>(&3001));
    assert!(
        !world.objects.has_component::<QueuedAction>(&3001),
        "queue consumed"
    );
    let mv = move_of(&world, 3001);
    assert_eq!((mv.dest_x, mv.dest_y), (500, 0));
    let a_packets = drain(&mut a_rx);
    assert!(has_opcode(
        &a_packets,
        server_packets::opcodes::MOVE_TO_LOCATION
    ));
    let b_packets = drain(&mut b_rx);
    assert!(has_opcode(
        &b_packets,
        server_packets::opcodes::MOVE_TO_LOCATION
    ));
}

#[test]
fn move_click_mid_swing_defers_to_swing_end() {
    let (mut world, mut a_rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 21;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 30);

    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    drain(&mut a_rx);
    let swing_end = world
        .comp::<model::components::combat::AttackState>(3001)
        .attack_end_tick;

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert_click_saved(&world, &mut a_rx, "no move mid-swing");
    assert_attacking(&world, 3001, "until the saved move replays");

    let remaining = swing_end - world.tick;
    advance_ticks(&mut world, remaining);
    let mv = move_of(&world, 3001);
    assert_eq!((mv.dest_x, mv.dest_y), (500, 0));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "MOVE_TO replaced the attack"
    );
}

#[test]
fn move_to_location_interpolates_and_arrives() {
    let (mut world, ..) = test_world();
    let mut mover_rx = runner(&mut world);
    let mut bystander_rx = ingame_player(&mut world, 2, 4002, 500, 500, 0);

    handle_move_to_location(&mut world, 1, &move_body((1000, 0, 0), (0, 0, 0), 1));

    next_packet(&mut mover_rx, server_packets::opcodes::MOVE_TO_LOCATION);
    assert!(
        mover_rx.try_recv().is_err(),
        "exactly one packet to the mover"
    );
    next_packet(&mut bystander_rx, server_packets::opcodes::MOVE_TO_LOCATION);

    let total_ticks = world.comp::<Movement>(4001).0.total_ticks;
    assert_eq!(
        total_ticks, 100,
        "distance 1000 / speed 100 * 10 ticks-per-sec"
    );

    for (step, ticks, x, moving) in [
        ("half way: linear interpolation", total_ticks / 2, 500, true),
        // A fraction of exactly 1 is still a step (the walk arrives only past
        // 1), so it stands on the spot...
        ("the rest of the way", total_ticks / 2, 1000, true),
        ("the next update", 1, 1000, false),
    ] {
        world.tick += ticks;
        crate::game_loop::space::movement::tick(&mut world);
        assert_eq!(at(&world, 4001), (x, 0, 0), "{step}");
        assert_eq!(
            world.objects.has_component::<Movement>(&4001),
            moving,
            "{step}"
        );
    }
}

#[test]
fn a_move_click_onto_the_origin_stops_the_walk_for_everyone() {
    let (mut world, ..) = test_world();
    let mut rx = runner(&mut world);
    let mut onlooker_rx = ingame_player(&mut world, 2, 4002, 100, 0, 0);
    drain(&mut rx);

    handle_move_to_location(
        &mut world,
        1,
        &move_body((100, 100, 100), (100, 100, 100), 1),
    );
    let opcodes: Vec<u8> = drain(&mut rx).iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            server_packets::opcodes::EX,
            server_packets::opcodes::STOP_MOVE,
            server_packets::opcodes::ACTION_FAIL,
        ],
        "standing"
    );
    assert!(!world.objects.has_component::<Movement>(&4001));

    handle_move_to_location(&mut world, 1, &move_body((5000, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&4001), "walking");
    drain(&mut rx);
    drain(&mut onlooker_rx);

    handle_move_to_location(&mut world, 1, &move_body((0, 0, 0), (0, 0, 0), 1));
    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "the walk is over"
    );
    for (who, rx) in [("mover", &mut rx), ("onlooker", &mut onlooker_rx)] {
        assert!(
            has_opcode(&drain(rx), server_packets::opcodes::STOP_MOVE),
            "the {who} sees the stop"
        );
    }
}

/// 4001 runs at 100 in the row of cells the wall crosses at cell 10 (x 160 to
/// 175).
fn runner_by_the_wall(x: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let rx = ingame_runner(&mut world, 4001, x, 8);
    (world, rx)
}

fn click_by_the_wall(from_x: i32, to_x: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = runner_by_the_wall(from_x);
    handle_move_to_location(&mut world, 1, &move_body((to_x, 8, 0), (from_x, 8, 0), 1));
    (world, rx)
}

/// A clamp that shortens a move by more than 30 units sends it to the path
/// worker; with no path, the walk goes to the clamped point.
#[test]
fn a_blocked_move_waits_for_the_path_worker_and_walks_up_to_the_wall() {
    use data::model::components::space::PathWait;
    let (mut world, mut mover_rx) = click_by_the_wall(8, 328);

    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "move deferred, not started"
    );
    assert!(world.objects.has_component::<PathWait>(&4001));
    assert!(
        mover_rx.try_recv().is_err(),
        "no packet until the path reply lands"
    );

    let seq = world.comp::<PathWait>(4001).seq;
    let no_path = geo::worker::PathEvent {
        seq,
        client_id: 1,
        object_id: 4001,
        to: (328, 8, 0),
        path: None,
    };
    handle_path_result(&mut world, no_path);
    let md = &world.comp::<Movement>(4001).0;
    assert_eq!((md.dest_x, md.dest_y), (152, 8), "up to the wall");
    assert_eq!(
        mover_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MOVE_TO_LOCATION
    );
}

#[test]
fn move_destination_is_clamped_by_geodata() {
    // A click into the wall cell itself is refused; past it, the clamp to x 152
    // is only 24 units short of the request.
    let (world, mut mover_rx) = click_by_the_wall(120, 176);

    let md = move_of(&world, 4001);
    assert_eq!(
        (md.dest_x, md.dest_y),
        (152, 8),
        "clamped to cell 9, before the wall"
    );
    let pkt = next_packet(&mut mover_rx, server_packets::opcodes::MOVE_TO_LOCATION);
    assert_eq!(
        i32_at(&pkt, 5),
        152,
        "MoveToLocation carries the clamped destination"
    );
}

#[test]
fn a_reclick_on_the_pathed_cell_is_answered_with_action_failed() {
    use data::model::movement::GeoPath;
    let (mut world, mut mover_rx) = runner_by_the_wall(8);
    handle_move_to_location(&mut world, 1, &move_body((100, 8, 0), (8, 8, 0), 1));
    let (gtx, gty) = (world.geo.get_geo_x(100), world.geo.get_geo_y(8));
    world.comp_mut::<Movement>(4001).0.geo_path = Some(GeoPath {
        points: vec![(50, 8, 0), (80, 8, 0), (100, 8, 0)],
        index: 0,
        accurate_tx: 100,
        accurate_ty: 8,
        gtx,
        gty,
    });
    drain(&mut mover_rx);
    handle_move_to_location(&mut world, 1, &move_body((100, 8, 0), (8, 8, 0), 1));
    assert_eq!(
        mover_rx.try_recv().unwrap(),
        network::server_packets::action_failed()
    );
}

#[test]
fn path_worker_round_trip_walks_around_wall() {
    use data::config::geoengine::PathConfig;
    use data::model::components::space::PathWait;
    use geo::{synthetic_region, wall_column_with_gap};

    let (mut world, ..) = test_world();
    // The wall is far from region edges, so that the search cannot skirt it
    // through unloaded void.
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

    let mut mover_rx = ingame_runner(&mut world, 4001, 8, 16008);
    handle_move_to_location(&mut world, 1, &move_body((328, 16008, 0), (8, 16008, 0), 1));
    assert!(world.objects.has_component::<PathWait>(&4001));

    let crate::game_loop::channel::GameEvent::Path(ev) = ev_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("worker reply")
    else {
        unreachable!("the path worker only sends path events")
    };
    handle_path_result(&mut world, ev);
    assert!(!world.objects.has_component::<PathWait>(&4001));

    let md = move_of(&world, 4001);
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

    let mut advances = 0;
    for _ in 0..10_000 {
        if !world.objects.has_component::<Movement>(&4001) {
            break;
        }
        world.tick += 1;
        visibility::movement_tick(&mut world);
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
    let pos = world.position(4001);
    assert_eq!(
        (pos.x, pos.y),
        (328, 16008),
        "arrived at the exact requested destination"
    );

    drop(world);
    worker.join().unwrap();
}

#[test]
fn move_into_wall_from_adjacent_cell_is_cancelled() {
    let (world, mut mover_rx) = click_by_the_wall(152, 168);

    assert!(
        !world.objects.has_component::<Movement>(&4001),
        "no movement into the wall"
    );
    assert_only_action_failed(&mut mover_rx);
}

#[test]
fn validate_position_reconciles_client_and_server() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    set_running(&mut world, 4001, 600.0);
    zones::revalidate_zone(&mut world, 4001, true);
    drain(&mut rx);

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 300, 0));
    assert_eq!(world.position(4001).z, 300);
    assert!(rx.try_recv().is_err(), "no correction for a trusted climb");

    // diffSq 270400 is within (250000, 360000) and within the move speed (600).
    handle_validate_position(&mut world, 1, &validate_position_body(1520, 1000, 300, 0));
    assert_eq!(
        world.position(4001).x,
        1000,
        "server position kept on drift"
    );
    let pkt = rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::VALIDATE_LOCATION);
    assert!(rx.try_recv().is_err());

    handle_validate_position(&mut world, 1, &validate_position_body(3000, 1000, 0, 0));
    assert_eq!(
        at(&world, 4001),
        (3000, 1000, 0),
        "snapped, z on the geodata floor"
    );
    let c = world.comp::<ClientPos>(4001);
    assert_eq!((c.x, c.y, c.z), (3000, 1000, 0));
}

#[test]
fn validate_position_descending_flyer_or_swimmer_keeps_client_z() {
    let fly = |world: &mut World| {
        set_running(world, 4001, 600.0);
        world.player_mut(4001).mount_type = 2;
    };
    let swim = |world: &mut World| {
        let speeds = world.comp_mut::<Speeds>(4001);
        speeds.swim_run_spd = 600.0;
        speeds.running = true;
        speeds.swimming = true;
    };
    // The swimmer is lower by less than the fall threshold, so that the fall
    // check stays out of it.
    let cases: [(&str, i32, i32, fn(&mut World)); 2] = [
        ("flyer stays aloft", 1500, 800, fly),
        ("swimmer stays in the water", 300, 100, swim),
    ];
    for (case, z, reported_z, start) in cases {
        let (mut world, ..) = test_world();
        install_wall_region(&mut world);
        let _rx = ingame_player(&mut world, 1, 4001, 1000, 1000, z);
        start(&mut world);
        world.position_mut(4001).z = z;
        let report = validate_position_body(3000, 1000, reported_z, 0);
        handle_validate_position(&mut world, 1, &report);
        assert_eq!(at(&world, 4001), (3000, 1000, reported_z), "{case}");
    }
}

#[test]
fn validate_position_ignored_while_teleporting() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    death::teleport_player(&mut world, 4001, 48765, 248_461, -6160);
    assert!(
        got(
            &drain(&mut rx),
            server_packets::opcodes::EX_TELEPORT_TO_LOCATION_ACTIVATE
        ),
        "ExTeleportToLocationActivate sent to the teleporting player"
    );

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    let pos = *world.position(4001);
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (48765, 248_461, -6155),
        "teleport destination kept (z lifted by 5)"
    );
    assert!(
        rx.try_recv().is_err(),
        "no correction packet while teleporting"
    );

    death::handle_appearing(&mut world, 1);
    assert!(!world.player(4001).teleporting);
    handle_validate_position(
        &mut world,
        1,
        &validate_position_body(48765, 248_461, -6160, 0),
    );
    let c = world.comp::<ClientPos>(4001);
    assert_eq!(
        (c.x, c.y, c.z),
        (48765, 248_461, -6160),
        "client pos tracked again"
    );
}

/// An answered watchdog must be cancelled, or its stale entry completes the
/// next teleport early.
#[test]
fn the_teleport_watchdog_completes_a_teleport_only_when_configured_and_unanswered() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    assert_eq!(world.cfg.character.teleport_watchdog_timeout_ticks, 0);

    death::teleport_player(&mut world, 4001, 48765, 248_461, -6160);
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "nothing armed while the feature is disabled"
    );
    world.tick += 10_000;
    death::teleport_watchdog_tick(&mut world);
    assert!(
        world.player(4001).teleporting,
        "still waiting on the client"
    );
    death::handle_appearing(&mut world, 1);

    world.cfg.character.teleport_watchdog_timeout_ticks = 600;
    death::teleport_player(&mut world, 4001, 1000, 1000, 0);
    assert_eq!(
        world.teleport_watchdog_due.get(&4001),
        Some(&(world.tick + 600)),
        "armed for tick + timeout"
    );
    death::handle_appearing(&mut world, 1);
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "an answered teleport leaves no armed watchdog"
    );

    world.tick += 300;
    death::teleport_player(&mut world, 4001, 48765, 248_461, -6160);
    assert_eq!(
        world.teleport_watchdog_due.get(&4001),
        Some(&(world.tick + 600))
    );
    drain(&mut rx);
    world.tick += 599;
    death::teleport_watchdog_tick(&mut world);
    assert!(world.player(4001).teleporting, "must not fire early");

    world.tick += 1;
    death::teleport_watchdog_tick(&mut world);
    assert!(
        !world.player(4001).teleporting,
        "watchdog completed the teleport (Java onTeleported)"
    );
    assert!(
        world.teleport_watchdog_due.is_empty(),
        "the fired entry is retired, not left to fire again"
    );
    assert!(
        has_opcode(&drain(&mut rx), 0x32),
        "the player is told about themselves at the destination"
    );
}

pub(crate) fn walking_to_cast(npc_oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = with_caster(combat_test_world().0, 3001);
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 700);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "walk-to-cast started"
    );
    (world, rx)
}

#[test]
fn move_click_cancels_walk_to_cast() {
    let (mut world, mut a_rx) = walking_to_cast(NPC_OID + 10);

    handle_move_to_location(&mut world, 1, &move_body((0, 300, 0), (0, 0, 0), 1));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "move click drops the walk-to-cast"
    );
    advance_world(&mut world, 60);
    assert!(!world.objects.has_component::<Casting>(&3001));
    let packets = drain(&mut a_rx);
    assert!(
        !has_opcode(&packets, server_packets::opcodes::MAGIC_SKILL_USE),
        "the cast never fires"
    );
}

#[test]
fn retarget_mid_walk_keeps_cast_intent() {
    for (bx, by) in [(300, 300), (700, 1500)] {
        let npc_a = NPC_OID + 60;
        let (mut world, mut a_rx) = walking_to_cast(npc_a);

        advance_world(&mut world, 2);
        let npc_b = NPC_OID + 61;
        spawn_monster(&mut world, npc_b, bx, by, 5000);
        handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
        handle_action(&mut world, 1, &action_body(npc_b, 0));
        drain(&mut a_rx);

        assert!(
            world.objects.has_component::<Intent>(&3001),
            "re-target must not drop the cast intent"
        );
        assert_eq!(
            world.comp::<TargetRef>(3001).0,
            Some(npc_b),
            "target switched to B"
        );
        advance_world(&mut world, 60);
        let packets = drain(&mut a_rx);
        assert!(
            has_opcode(&packets, server_packets::opcodes::MAGIC_SKILL_USE),
            "cast fires at the snapshotted target after the walk"
        );
        assert!(
            nvit(&world, npc_a).cur_hp < 5000.0,
            "nuke landed on monster A"
        );
        assert_eq!(nvit(&world, npc_b).cur_hp, 5000.0, "monster B untouched");
    }
}

/// The destination is inset a little inside reach: the exact boundary rounds to
/// just outside it and the chase loops without casting.
#[test]
fn walk_to_cast_boundary_rounding_still_casts() {
    let (mut world, mut a_rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 64;
    spawn_monster(&mut world, npc_oid, 500, 500, 5000);
    select(&mut world, &mut a_rx, npc_oid);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "walk-to-cast started"
    );

    advance_world(&mut world, 20);
    assert_the_walk_became_a_cast(&world);
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::MAGIC_SKILL_USE),
        "the cast fires"
    );
}

#[test]
fn walk_to_cast_target_death_keeps_the_walk() {
    let npc_oid = NPC_OID + 11;
    let (mut world, _rx) = walking_to_cast(npc_oid);

    world.vitals_mut(npc_oid).dead = true;
    advance_world(&mut world, 1);
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "a dead target does not end the walk-to-cast"
    );
    assert!(!world.objects.has_component::<Casting>(&3001));
}

fn client_stuck(world: &mut World, at: (i32, i32, i32), heading: i32) {
    let mut w = PacketWriter::new();
    for v in [at.0, at.1, at.2, heading] {
        w.write_i32(v);
    }
    send(world, 1, cp::opcodes::CANNOT_MOVE_ANYMORE, w.into_bytes());
}

/// The stop applies only to a moving player; otherwise a hand-built packet
/// could place its sender anywhere.
#[test]
fn a_client_stuck_report_stops_the_walk_where_it_says() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    for oid in [3001, 3002] {
        set_running(&mut world, oid, 100.0);
    }

    drain(&mut a_rx);
    drain(&mut b_rx);

    client_stuck(&mut world, (40_000, 40_000, 0), 16384);
    assert_eq!(pos(&world, 3001), (0, 0), "standing, it stays where it was");
    for (who, rx) in [("mover", &mut a_rx), ("onlooker", &mut b_rx)] {
        assert!(
            !has_opcode(&drain(rx), server_packets::opcodes::STOP_MOVE),
            "no StopMove for the {who}"
        );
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

    client_stuck(&mut world, (300, 0, 0), 16384);

    assert!(
        !world.objects.has_component::<Movement>(&3001),
        "the walk is dropped, not resumed toward 5000"
    );
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "the attack intention survives"
    );
    let p = world.position(3001);
    assert_eq!(
        (p.x, p.y, p.z, p.heading),
        (300, 0, 0, 16384),
        "the player lands where the client reported"
    );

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

    advance_ticks(&mut world, 5);
    let p = world.position(3001);
    assert_eq!(p.x, 300, "no drift after the stop");
}

#[test]
fn sitting_down_and_standing_up_each_take_an_animation() {
    let (mut world, ..) = cast_test_world();
    // The fixture ships the action table empty: without this row the sit
    // request does nothing and the test passes vacuously.
    world
        .data
        .action_data
        .insert_row_for_test(actions::action::SIT_STAND, "SitStand", 0);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);
    let seated = |w: &World| sit_stand::is_sitting(w, 3001);
    let blocked = |w: &World| abnormal::is_blocked_from_actions(w, 3001);

    actions::handle_request_action_use(&mut world, 1, &action_use_body(0));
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

    advance_ticks(&mut world, 26);
    assert!(seated(&world), "still seated after the animation");
    assert!(!blocked(&world), "but free to act again");

    actions::handle_request_action_use(&mut world, 1, &action_use_body(0));
    assert!(
        seated(&world),
        "standing up is not instant — the flag holds through the animation"
    );
    advance_ticks(&mut world, 26);
    assert!(!seated(&world), "on their feet");
}

/// The sitter gets `ChairSit` twice, onlookers once.
#[test]
fn sitting_with_a_throne_targeted_sends_chair_sit() {
    const THRONE_OID: i32 = 50_010;
    const THRONE_ID: i32 = 19_210_010;
    let (mut world, ..) = cast_test_world();
    world
        .data
        .action_data
        .insert_row_for_test(actions::action::SIT_STAND, "SitStand", 0);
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
    world.comp_mut::<TargetRef>(3001).0 = Some(THRONE_OID);
    drain(&mut rx);
    drain(&mut b_rx);

    actions::handle_request_action_use(&mut world, 1, &action_use_body(0));

    assert!(sit_stand::is_sitting(&world, 3001));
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

    sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert_eq!(
        crate::game_loop::combat::target::current(&world, 3001),
        Some(3002),
        "still selected once seated"
    );
    assert!(
        !has_opcode(&drain(&mut rx), server_packets::opcodes::TARGET_UNSELECTED),
        "no TargetUnselected"
    );
}

#[test]
fn sitting_selects_the_seated_regen_multiplier() {
    use crate::game_loop::stats::regen::{move_type_of, run_regen_tick};
    use data::model::stats::MoveType;
    let (mut world, ..) = cast_test_world();
    let mut t = world.data.player_templates.get(0).unwrap().clone();
    t.hp_regen_table = vec![10.0; 90];
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let hp_gain = |world: &mut World| {
        world.vitals_mut(3001).cur_hp = 1.0;
        run_regen_tick(world);
        hp_of(world, 3001) - 1.0
    };

    assert_eq!(move_type_of(&world, 3001), MoveType::Standing);
    let standing = hp_gain(&mut world);
    assert!(standing > 0.0, "the fixture regenerates");

    sit_stand::sit_down(&mut world, 3001);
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

#[test]
fn taking_a_hit_stands_a_seated_player_up() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, 3002, 60, 0);
    world.vitals_mut(3001).cur_hp = 500.0;
    sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(sit_stand::is_sitting(&world, 3001));

    combat::player_receive_damage(&mut world, 3001, 3002, 50.0);
    advance_ticks(&mut world, 26);
    assert!(
        !sit_stand::is_sitting(&world, 3001),
        "a hit puts them back on their feet"
    );
}

#[test]
fn a_shopkeeper_cannot_stand_while_the_store_is_open() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    world.player_mut(3001).store_type = 1;

    sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(
        sit_stand::is_sitting(&world, 3001),
        "the store keeps them seated"
    );

    world.player_mut(3001).store_type = 0;
    sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(!sit_stand::is_sitting(&world, 3001));
}

/// The seated state refuses casting, attacking and moving, also after the 2.5 s
/// sit animation's block has lapsed.
#[test]
fn a_seated_player_cannot_cast_attack_or_move_once_the_animation_lapses() {
    use data::model::components::combat::Intent;
    use data::model::components::space::Movement;

    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    let npc_oid = NPC_OID + 22;
    spawn_monster(&mut world, npc_oid, 30, 0, 100_000);

    sit_stand::sit_down(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(sit_stand::is_sitting(&world, 3001));
    assert!(
        !abnormal::is_blocked_from_actions(&world, 3001),
        "the animation block has lapsed — only the seated state is left to say no"
    );
    drain(&mut rx);
    drain(&mut b_rx);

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

    // The target is selected first: a request on an unselected target only
    // selects it.
    set_target(&mut world, 1, 3001, Some(npc_oid));
    drain(&mut rx);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "no attack intent from the chair"
    );
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::ACTION_FAIL),
        "the attack click is answered with ActionFailed"
    );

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
    assert_eq!(world.position(3001).x, 0, "and no drift");

    sit_stand::stand_up(&mut world, 3001);
    advance_ticks(&mut world, 26);
    assert!(!sit_stand::is_sitting(&world, 3001));
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(3002, 0));
    assert_cast_starts(&mut world, 1177, true, "standing, the cast goes through");
}

/// Sitting cuts the swing but must keep the combat stance, or `AutoAttackStop`
/// is never sent.
#[test]
fn sitting_down_keeps_the_combat_stance_ticking_toward_its_own_expiry() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 23;
    spawn_monster(&mut world, npc_oid, 30, 0, 100_000);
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

    world.objects.remove_component::<Casting>(&3001);
    if let Some(st) = world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&3001)
    {
        st.attack_end_tick = 0;
    }
    sit_stand::sit_down(&mut world, 3001);
    assert!(sit_stand::is_sitting(&world, 3001));
    assert!(
        combat::has_attack_stance(&world, 3001),
        "sitting does not sheathe the sword — Java's breakAttack only ends the swing"
    );
    drain(&mut rx);

    // Advance the timers only: under a full world tick the monster swings back
    // and re-arms the stance.
    advance_ticks(&mut world, combat::COMBAT_STANCE_TICKS + 1);
    combat::stance_tick(&mut world);
    assert!(
        !combat::has_attack_stance(&world, 3001),
        "the stance expires on schedule instead of hanging forever"
    );
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::AUTO_ATTACK_STOP),
        "and the client is told to sheathe it"
    );
}

fn gm_in_tele_mode(mode: AdminTeleportType) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4101, 1000, 1000, 0);
    world.player_mut(4101).tele_mode = mode;
    drain(&mut rx);
    (world, rx)
}

fn click_east(world: &mut World, from_x: i32, x: i32) {
    let click = move_body((x, 1000, 0), (from_x, 1000, 0), 1);
    handle_move_to_location(world, 1, &click);
}

#[test]
fn demonic_tele_mode_teleports_the_click_and_disarms() {
    let (mut world, mut rx) = gm_in_tele_mode(AdminTeleportType::Demonic);

    click_east(&mut world, 1000, 1500);

    assert_eq!(pos(&world, 4101), (1500, 1000), "warped to the click");
    assert!(
        !world.objects.has_component::<Movement>(&4101),
        "a teleport, not a walk"
    );
    let out = drain(&mut rx);
    assert!(
        has_opcode(&out, server_packets::opcodes::TELEPORT_TO_LOCATION),
        "TeleportToLocation went out"
    );
    assert!(
        has_opcode(&out, server_packets::opcodes::ACTION_FAIL),
        "Java answers the consumed click with ActionFailed"
    );
    assert_eq!(
        world.player(4101).tele_mode,
        AdminTeleportType::Normal,
        "one-shot latch"
    );

    world.player_mut(4101).teleporting = false;
    click_east(&mut world, 1500, 1700);
    assert!(
        world.objects.has_component::<Movement>(&4101),
        "back to walking"
    );
}

/// Charge mode, unlike the other two teleport modes, stays armed after the
/// click.
#[test]
fn charge_tele_mode_slides_with_the_flourish_and_stays_armed() {
    let (mut world, mut rx) = gm_in_tele_mode(AdminTeleportType::Charge);

    click_east(&mut world, 1000, 1600);

    assert_eq!(pos(&world, 4101), (1600, 1000), "slid to the click");
    let out = drain(&mut rx);
    assert!(
        has_opcode(&out, server_packets::opcodes::FLY_TO_LOCATION),
        "the charge fly"
    );
    assert!(
        has_opcode(&out, server_packets::opcodes::MAGIC_SKILL_USE),
        "skill 30012's cast"
    );
    assert!(
        has_opcode(&out, server_packets::opcodes::MAGIC_SKILL_LAUNCHED),
        "…and its launch"
    );
    assert!(
        !has_opcode(&out, server_packets::opcodes::TELEPORT_TO_LOCATION),
        "a slide, not a teleport — no loading screen"
    );
    assert_eq!(
        world.player(4101).tele_mode,
        AdminTeleportType::Charge,
        "charge mode is sticky until //teleto end"
    );
}

#[test]
fn sayune_tele_mode_jumps_and_disarms() {
    let (mut world, mut rx) = gm_in_tele_mode(AdminTeleportType::Sayune);
    let mut onlooker_rx = ingame_player(&mut world, 2, 4105, 1100, 1000, 0);
    drain(&mut rx);
    drain(&mut onlooker_rx);

    click_east(&mut world, 1000, 1400);

    assert_eq!(pos(&world, 4101), (1400, 1000));
    let jump = server_packets::ex_fly_move(
        4101,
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
        4101,
        server_packets::SAYUNE_ONE_WAY_LOC,
        -1,
        (1400, 1000, 0),
        (1400, 1000, 0),
    );
    assert!(
        drain(&mut onlooker_rx).iter().any(|p| p[..] == seen[..]),
        "the onlooker sees the jump"
    );
    let gm = world.player(4101);
    assert_eq!(gm.tele_mode, AdminTeleportType::Normal, "one-shot latch");
    assert!(!gm.blink_active);
}

#[test]
fn a_slide_survives_the_clients_stale_position_report() {
    let (mut world, mut rx) = gm_in_tele_mode(AdminTeleportType::Charge);
    set_running(&mut world, 4101, 120.0);
    click_east(&mut world, 1000, 1400);
    assert!(
        world.player(4101).blink_active,
        "the fly armed the blink guard"
    );
    drain(&mut rx);

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    assert_eq!(world.position(4101).x, 1400, "the slide stands");
    // The guard clears one tick (100 ms) after the swallowed report.
    assert!(
        world.player(4101).blink_active,
        "the guard stays up until its 100 ms task"
    );
    advance_ticks(&mut world, 1);
    assert!(!world.player(4101).blink_active, "guard spent");

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 0, 0));
    assert_eq!(
        world.position(4101).x,
        1000,
        "ordinary out-of-sync handling is back"
    );
}

fn walker_towards_x_1000(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = runner(world);
    handle_move_to_location(world, 1, &move_body((2000, 0, 0), (0, 0, 0), 1));
    assert!(world.objects.has_component::<Movement>(&4001));
    drain(&mut rx);
    rx
}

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
    world.position(4001).x
}

#[test]
fn a_door_that_shuts_on_the_way_stops_the_walker() {
    let (mut world, ..) = test_world();
    register_door(&mut world, 1000, true);
    let mut rx = walker_towards_x_1000(&mut world);
    advance_world(&mut world, 20);
    world.geo.doors.set_open(1, false);
    let x = walk_until_stopped(&mut world);
    assert!((900..995).contains(&x), "stopped short of the door: {x}");
    let out = drain(&mut rx);
    assert!(
        has_opcode(&out, server_packets::opcodes::STOP_MOVE),
        "StopMove"
    );
}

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
    register_door(&mut world, 1500, true);
    handle_move_to_location(&mut world, 1, &move_body((2000, 0, 0), (x, 0, 0), 1));
    assert_eq!(
        walk_until_stopped(&mut world),
        2000,
        "through the open door"
    );
}

fn register_door(world: &mut World, x: i32, open: bool) {
    Arc::get_mut(&mut world.geo).unwrap().doors.register(
        1,
        [x - 5, x + 5, x + 5, x - 5],
        [-300, -300, 300, 300],
        -100,
        300,
        open,
    );
}

fn runner(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    ingame_runner(world, 4001, 0, 0)
}

#[test]
fn a_keyboard_walk_ignores_geodata_until_it_runs_into_it() {
    let (mut world, ..) = test_world();
    register_door(&mut world, 1000, false);
    let mut rx = runner(&mut world);

    world.cfg.character.keyboard_movement = false;
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 0));
    assert!(!world.objects.has_component::<Movement>(&4001), "off");
    assert!(drain(&mut rx).is_empty(), "off");
    world.cfg.character.keyboard_movement = true;

    handle_move_to_location(&mut world, 1, &move_body((2000, 0, 0), (0, 0, 0), 0));
    let m = world.comp::<Movement>(4001);
    assert_eq!(m.0.dest_x, 2000, "not cut short at the door");
    assert!(world.player(4001).cursor_key_movement);
    assert_eq!(walk_until_stopped(&mut world), 0, "back at the start");
    assert!(!world.player(4001).cursor_key_movement);

    handle_move_to_location(&mut world, 1, &move_body((300, 0, 0), (0, 0, 0), 0));
    assert_eq!(walk_until_stopped(&mut world), 300, "arrives");
    assert!(!world.player(4001).cursor_key_movement);
}

#[test]
fn sitting_on_the_move_waits_for_the_arrival() {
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

#[test]
fn a_player_past_a_shut_door_is_put_back_on_the_next_order() {
    let (mut world, ..) = test_world();
    register_door(&mut world, 1000, false);
    let mut rx = runner(&mut world);
    crate::game_loop::space::position::set_position(&mut world, 4001, (1200, 0, 0));
    handle_move_to_location(&mut world, 1, &move_body((1500, 0, 0), (1200, 0, 0), 1));
    assert!(!world.objects.has_component::<Movement>(&4001));
    let p = world.position(4001);
    assert_eq!((p.x, p.y, p.z), (0, 0, 0));
    let out = drain(&mut rx);
    assert!(has_opcode(&out, server_packets::opcodes::STOP_MOVE));
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
}

#[test]
fn validate_position_moves_the_last_server_position_up_to_a_shut_door() {
    let (mut world, ..) = test_world();
    register_door(&mut world, 1000, false);
    let _rx = runner(&mut world);
    let last = |w: &World| w.player(4001).last_server_position;
    crate::game_loop::space::position::set_position(&mut world, 4001, (900, 0, 0));
    handle_validate_position(&mut world, 1, &validate_position_body(900, 0, 0, 0));
    assert_eq!(last(&world), (900, 0, 0));
    handle_validate_position(&mut world, 1, &validate_position_body(1100, 0, 0, 0));
    assert_eq!(last(&world), (900, 0, 0), "not across the door");
}

#[test]
fn a_flying_transform_flies() {
    const BIRD: i32 = 9001;
    const GROUND: i32 = 9002;
    let (mut world, ..) = test_world();
    for (id, kind) in [(BIRD, "FLYING"), (GROUND, "NON_COMBAT")] {
        world.data.transforms.insert_xml_for_test(&format!(
            r#"<list><transform id="{id}" type="{kind}"><Male></Male><Female></Female></transform></list>"#
        ));
    }
    let _rx = runner(&mut world);
    crate::game_loop::space::position::set_position(&mut world, 4001, (-170_000, 0, 0));
    for (form, flies) in [(GROUND, false), (BIRD, true)] {
        crate::game_loop::admin::transforms::apply_transform_state(&mut world, 4001, form, false);
        let p = world.player(4001);
        assert_eq!((p.transform_id, p.is_flying()), (form, flies));
        crate::game_loop::admin::transforms::remove_transform_state(&mut world, 4001);
        let p = world.player(4001);
        assert!(!p.is_flying());
    }
}

#[test]
fn a_click_into_solid_ground_is_refused() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 120, 8, 0);
    handle_move_to_location(&mut world, 1, &move_body((168, 8, 0), (120, 8, 0), 1));
    assert!(!world.objects.has_component::<Movement>(&4001));
    assert_eq!(drain(&mut rx)[0][0], server_packets::opcodes::ACTION_FAIL);
}

/// The 80-unit walk is under the per-tick revalidate's 100-unit filter, so
/// arriving must revalidate.
#[test]
fn arriving_revalidates_the_zone() {
    use data::model::components::space::ZoneFlags;
    use data::zone_data::ZoneKind;
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::Peace, 50, 1000, -1000, 1000);
    let _rx = ingame_player(&mut world, 1, 4001, 0, 0, 0);
    world.comp_mut::<Speeds>(4001).run_spd = 100.0;
    zones::revalidate_zone(&mut world, 4001, true);
    let peace = |world: &World| world.comp::<ZoneFlags>(4001).mask & ZoneKind::Peace.bit() != 0;
    assert!(!peace(&world), "starts outside");

    handle_move_to_location(&mut world, 1, &move_body((80, 0, 0), (0, 0, 0), 1));
    advance_world(&mut world, 30);
    assert!(!world.objects.has_component::<Movement>(&4001), "arrived");
    assert!(peace(&world), "the arrival revalidated the zone");
}

#[test]
fn an_attack_click_during_a_cast_is_refused_not_kept() {
    use data::model::components::combat::Intent;

    let (mut world, [mut rx, _b_rx]) = with_two_casters(combat_test_world().0, 3001, 3002, 100);
    let npc_oid = NPC_OID + 24;
    spawn_monster(&mut world, npc_oid, 30, 0, 100_000);

    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
    set_target(&mut world, 1, 3001, Some(npc_oid));
    drain(&mut rx);

    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::ACTION_FAIL),
        "refused with ActionFailed"
    );
    assert!(
        !world.objects.has_component::<Intent>(&3001),
        "no attack parked behind the cast"
    );
}

#[test]
fn a_low_level_player_cannot_attack_a_cursed_weapon_wielder() {
    use data::model::components::combat::Intent;

    let (mut world, [mut rx, _b_rx]) = with_two_casters(combat_test_world().0, 3001, 3002, 100);
    world.player_mut(3001).level = 20;
    world.player_mut(3002).cursed_weapon_equipped_id = 8190;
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

    world.player_mut(3001).level = 21;
    assert!(!crate::game_loop::combat::pvp::cursed_weapon_blocks(
        &world, 3001, 3002, false
    ));
    world.player_mut(3002).level = 20;
    assert!(crate::game_loop::combat::pvp::cursed_weapon_blocks(
        &world, 3001, 3002, true
    ));
}

#[test]
fn a_step_off_the_map_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = runner(&mut world);
    for target in [(500, 0, i32::MAX), (i32::MIN, 0, 0)] {
        drain(&mut rx);
        handle_move_to_location(&mut world, 1, &move_body(target, (0, 0, 0), 0));
        next_packet(&mut rx, server_packets::opcodes::ACTION_FAIL);
        assert!(!world.objects.has_component::<Movement>(&4001));
    }
}
