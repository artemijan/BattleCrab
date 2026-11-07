//! `admin/teleport.rs` — the teleport commands and the click-to-move latch.

use super::*;

/// `//teleport x y z` moves the GM to those coordinates and broadcasts a
/// TeleportToLocation.
#[test]
fn admin_teleport_moves_gm_to_coords() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7104, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("teleport 100 200 300"));
    let pos = *world.objects.get_component::<Position>(&7104).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (100, 200, 305),
        "moved to coords (z lifted by 5)"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "TeleportToLocation broadcast"
    );
}

/// `//recall <name>` brings the named online player to the GM's location,
/// scattered by the teleport offset (Java `teleToLocation(loc, true, …)`).
#[test]
fn admin_recall_brings_player_to_gm() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7105, 100);
    let mut other_rx = ingame_player_access(&mut world, 2, 7106, 0);
    drain(&mut gm_rx);
    drain(&mut other_rx);

    set_position(&mut world, 7105, (500, 600, 700));
    on_packet(&mut world, 1, build_admin("recall P7106"));
    let pos = *world.objects.get_component::<Position>(&7106).unwrap();
    let offset = world.cfg.character.teleport_offset();
    assert!(
        (pos.x - 500).abs() <= offset && (pos.y - 600).abs() <= offset && pos.z == 705,
        "recalled to the GM's position, within the offset: {pos:?}"
    );
}

/// The Character panel's "Go To" button (`admin_goto_char_menu <name>`) sends
/// the GM to the character already picked on the previous page: Java
/// `World.getPlayer(command.substring(21))`, never the GM's target.
#[test]
fn admin_goto_char_menu_uses_the_named_character_not_the_target() {
    use model::components::space::Position;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7305, 100);
    let mut other_rx = ingame_player_access(&mut world, 2, 7306, 0);
    drain(&mut gm_rx);
    drain(&mut other_rx);

    set_position(&mut world, 7306, (1500, 1600, 1700));
    // Nothing selected on the GM: the button follows the name, not a target.
    assert!(
        world
            .objects
            .get_component::<TargetRef>(&7305)
            .is_none_or(|t| t.0.is_none()),
        "GM has no target selected"
    );
    on_packet(&mut world, 1, build_admin("goto_char_menu P7306"));
    let pos = *world.objects.get_component::<Position>(&7305).unwrap();
    // `teleToLocation(loc, true, …)`: scattered by up to `MaxOffsetOnTeleport`.
    assert!(
        (pos.x - 1500).abs() <= 50 && (pos.y - 1600).abs() <= 50 && pos.z == 1705,
        "GM teleported next to the named character: {pos:?}"
    );

    // A stale target must not win over the name argument either.
    set_position(&mut world, 7306, (2500, 2600, 2700));
    world.objects.add_components(&7305, TargetRef(Some(7305)));
    on_packet(&mut world, 1, build_admin("goto_char_menu P7306"));
    let pos = *world.objects.get_component::<Position>(&7305).unwrap();
    assert!(
        (pos.x - 2500).abs() <= 50 && (pos.y - 2600).abs() <= 50 && pos.z == 2705,
        "the name argument beats the GM's own selection: {pos:?}"
    );
}

/// `//gonorth <offset>` moves the GM north (-y) by the offset.
#[test]
fn admin_gonorth_moves_gm() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8909, 100);
    drain(&mut gm_rx);
    let y0 = world.objects.get_component::<Position>(&8909).unwrap().y;
    on_packet(&mut world, 1, build_admin("gonorth 200"));
    assert_eq!(
        world.objects.get_component::<Position>(&8909).unwrap().y,
        y0 - 200
    );
}

/// The "Additional Movement Options" button on `teleports.htm` fires
/// `bypass -h admin_tele`, which Java answers with `showTeleportWindow` →
/// `html/admin/move.htm`: the nudge pad, the click-to-move mode row, the GM
/// speed row and the tele/walk box. The port used to alias `admin_tele` onto
/// the *coordinate* teleport, so the button answered "Usage: //teleport <x> <y>
/// <z>" and the window never opened.
#[test]
fn admin_tele_opens_the_additional_movement_options_window() {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("tele"));
    let out = drain(&mut gm_rx);
    let html = last_admin_html(&out).expect("a page came back");
    assert!(
        html.contains("Teleport Menu") && html.contains("admin_instant_move"),
        "move.htm, not teleports.htm: {html}"
    );
    // The old aliasing answered with the usage line instead of a page.
    assert_eq!(
        count_system_messages(&out),
        0,
        "the button opens a window, it does not complain about coordinates"
    );
}

/// The "Move:" row of `move.htm` arms `Player.setTeleMode(...)`; the click that
/// follows is consumed by `MoveToLocation`. Each of the three armed
/// modes announces itself with Java's exact line; "Normal mode" (`//teleto
/// end`) disarms silently.
#[test]
fn teleto_mode_words_arm_the_click_to_move_latch() {
    use crate::enums::AdminTeleportType;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8921, 100);
    drain(&mut gm_rx);
    let mode = |w: &World| w.objects.get_component::<Player>(&8921).unwrap().tele_mode;

    assert_eq!(mode(&world), AdminTeleportType::Normal, "off by default");

    on_packet(&mut world, 1, build_admin("instant_move"));
    assert_eq!(mode(&world), AdminTeleportType::Demonic);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1, "ready line");

    on_packet(&mut world, 1, build_admin("teleto sayune"));
    assert_eq!(mode(&world), AdminTeleportType::Sayune);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1);

    on_packet(&mut world, 1, build_admin("teleto charge"));
    assert_eq!(mode(&world), AdminTeleportType::Charge);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1);

    on_packet(&mut world, 1, build_admin("teleto end"));
    assert_eq!(mode(&world), AdminTeleportType::Normal, "disarmed");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        0,
        "Java's `admin_teleto end` arm sends no line"
    );
}

/// A bare `//teleto` does nothing in Java: only the three mode words have an
/// arm, and `admin_teleto` is not `startsWith("admin_teleport")`.
#[test]
fn bare_teleto_does_nothing() {
    use crate::enums::AdminTeleportType;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8922, 100);
    let mut other_rx = ingame_player_access(&mut world, 2, 8923, 0);
    drain(&mut gm_rx);
    drain(&mut other_rx);
    set_position(&mut world, 8923, (2500, 2600, 2700));
    world.objects.add_components(&8922, TargetRef(Some(8923)));

    on_packet(&mut world, 1, build_admin("teleto"));
    let pos = *world.objects.get_component::<Position>(&8922).unwrap();
    assert_ne!((pos.x, pos.y), (2500, 2600), "not teleported to the target");
    assert!(drain(&mut gm_rx).is_empty(), "and nothing is said");
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8922)
            .unwrap()
            .tele_mode,
        AdminTeleportType::Normal,
        "no latch armed"
    );
}

/// `//walk <x> <y> <z>` — the "Walk" button beside "Tele" on `move.htm`. Java
/// sets `AI_INTENTION_MOVE_TO`, so the GM *walks* there; the port used to alias
/// it onto the coordinate teleport, which made the two buttons identical.
#[test]
fn admin_walk_walks_instead_of_teleporting() {
    use model::components::space::Movement;
    use model::components::stats::Speeds;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8924, 100);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&8924).unwrap();
        speeds.run_spd = 120.0;
        speeds.running = true;
    }
    set_position(&mut world, 8924, (1000, 1000, 0));
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("walk 1300 1000 0"));

    assert!(
        world.objects.has_component::<Movement>(&8924),
        "a walk is in flight"
    );
    assert_eq!(
        world.objects.get_component::<Position>(&8924).unwrap().x,
        1000,
        "still at the start — it walks there, it does not jump"
    );
    let out = drain(&mut gm_rx);
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION),
        "no teleport"
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_LOCATION),
        "a MoveToLocation instead"
    );
}

/// **The movement toggle draws the walk line.** Enabling while standing is
/// clean; once the GM walks, the beat sends the green destination line.
#[test]
fn debug_panel_movement_toggle_draws_walk_line() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7961, 100);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&7961).unwrap();
        speeds.run_spd = 100.0;
        speeds.running = true;
    }
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("debug movement on"));
    drain(&mut gm_rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    // The test world doesn't interpolate movement — walk the position
    // forward by hand so the beat sees >15 units from its anchor.
    world
        .objects
        .get_component_mut::<Position>(&7961)
        .unwrap()
        .x += 100;
    advance_ticks(&mut world, 3);
    assert!(
        drain(&mut gm_rx).iter().any(|p| is_ex(p, 0x11)),
        "movement line drawn while walking"
    );
}

/// `AdminMenu.teleportToCharacter` reopens `charmanage.htm` on every path but
/// the offline name, which returns straight out. A bare button is
/// `substring(21)` running off the end: nothing at all.
#[test]
fn goto_char_reopens_the_page_except_for_an_offline_name() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7811, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("goto_char_menu"));
    assert!(drain(&mut gm_rx).is_empty(), "bare: nothing");

    on_packet(&mut world, 1, build_admin("goto_char_menu Nobody"));
    let pkts = drain(&mut gm_rx);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE
        ),
        "THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE"
    );
    assert!(!has_admin_html(&pkts), "no char-manage page");

    // Your own name is refused by message, but the page still re-opens.
    on_packet(&mut world, 1, build_admin("goto_char_menu P7811"));
    let pkts = drain(&mut gm_rx);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF
        ),
        "YOU_CANNOT_USE_THIS_ON_YOURSELF"
    );
    assert!(
        has_admin_html(&pkts),
        "the self refusal still re-opens charmanage.htm"
    );
}

/// `//teleportto <name>` sends the GM to a *named* player. Java's two guards:
/// an unknown name answers `INVALID_TARGET`, and your own name answers
/// `YOU_CANNOT_USE_THIS_ON_YOURSELF` — neither moves anybody.
#[test]
fn admin_teleportto_moves_the_gm_to_a_named_player() {
    use model::components::space::Position;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7120, 100);
    let _target_rx = ingame_player(&mut world, 2, 7121, 50_000, 60_000, -3000);
    {
        let p = world.objects.get_component_mut::<Player>(&7121).unwrap();
        p.name = "Wanda".into();
    }
    let gm_pos = |w: &World| {
        let p = w.objects.get_component::<Position>(&7120).unwrap();
        (p.x, p.y)
    };
    let start = gm_pos(&world);
    drain(&mut gm_rx);

    // The assertions below check system-message *ids*, not just a count: a
    // self-teleport is positionally invisible (you land where you already are),
    // so the refusal message is the only witness that the guard fired at all.

    // Unknown name: INVALID_TARGET, nobody moves.
    on_packet(&mut world, 1, build_admin("teleportto Nobody"));
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::INVALID_TARGET],
        "an unknown name answers INVALID_TARGET"
    );
    assert_eq!(gm_pos(&world), start, "and moves nothing");

    // Own name: refused with Java's own message, not the success line.
    let gm_name = world
        .objects
        .get_component::<Player>(&7120)
        .unwrap()
        .name
        .clone();
    on_packet(&mut world, 1, build_admin(&format!("teleportto {gm_name}")));
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF],
        "targeting yourself is refused — and refusing is only observable here, \
         since teleporting to yourself would not move you"
    );
    assert_eq!(gm_pos(&world), start, "still put");

    // A real name: the GM lands on them, within the teleport offset.
    on_packet(&mut world, 1, build_admin("teleportto Wanda"));
    let (x, y) = gm_pos(&world);
    let offset = world.cfg.character.teleport_offset();
    assert!(
        (x - 50_000).abs() <= offset && (y - 60_000).abs() <= offset,
        "the GM is moved onto the named player: {:?}",
        (x, y)
    );
}

/// `//instancezone` draws the per-character reuse page. The table is always
/// empty here — no template on this dist ever writes a reuse time — so what
/// this pins is the page, the subject resolution and the clear's messaging.
#[test]
fn admin_instancezone_draws_the_reuse_page_for_a_named_player() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 7403, 100);
    let mut victim_rx = ingame_player_access(&mut world, 2, 7404, 0);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("instancezone P7404"));
    let page = last_admin_html(&drain(&mut rx)).expect("instance page");
    assert!(page.contains("Character Instances"));
    assert!(
        page.contains("Instances for P7404"),
        "the named player is the subject, not the GM"
    );

    // Offline / unknown name: two lines and no page.
    on_packet(&mut world, 1, build_admin("instancezone Nobody"));
    let pkts = drain(&mut rx);
    assert!(last_admin_html(&pkts).is_none());
    assert_eq!(count_system_messages(&pkts), 2, "not-online + usage");

    // The clear tells both sides and redraws the GM's page.
    drain(&mut victim_rx);
    on_packet(&mut world, 1, build_admin("instancezone_clear P7404 136"));
    assert!(
        count_system_messages(&drain(&mut victim_rx)) >= 1,
        "the player is told their reuse was cleared"
    );
    assert!(
        last_admin_html(&drain(&mut rx))
            .expect("page redrawn")
            .contains("Character Instances")
    );
}

/// The `AdminTeleport` if-chain, `AdminGmSpeed` and `AdminSuperHaste` against
/// Java: arm order, `substring` cuts and the quirks the module doc lists.
mod against_java {
    use super::*;

    fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    }

    fn gm(world: &mut World, cmd: &str) {
        crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
    }

    fn pos(world: &World, oid: i32) -> (i32, i32, i32) {
        let p = world.objects.get_component::<Position>(&oid).unwrap();
        (p.x, p.y, p.z)
    }

    /// The coordinate arm catches every `admin_teleport…` the earlier arms
    /// missed: bad numbers, `//teleport_to_character` with an argument and a
    /// bare `//teleportto` all answer "Wrong coordinates!". Floats truncate.
    #[test]
    fn coordinate_arm_catches_the_misses() {
        let (mut world, ..) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8301, 100);
        drain(&mut gm_rx);
        for cmd in [
            "admin_teleport 1 x",
            "admin_teleport 1",
            "admin_teleport_to_character x",
            "admin_teleportto",
            "admin_teleport 1 2 z",
        ] {
            gm(&mut world, cmd);
            assert_eq!(
                texts(&drain(&mut gm_rx)),
                vec!["Wrong coordinates!"],
                "{cmd}"
            );
        }
        gm(&mut world, "admin_teleport 100.9 200.2 300.7");
        assert_eq!(pos(&world, 8301), (100, 200, 305));
    }

    /// `//move_to`: bare is `teleports.htm`, a bad token is the usage line plus
    /// the page, too few tokens is "Wrong or no Coordinates given.", and the
    /// success line echoes the raw argument text.
    #[test]
    fn move_to_outcomes() {
        let (mut world, ..) = admin_world();
        world.data.root = crate::data::DIST_GAME.to_string();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8302, 100);
        drain(&mut gm_rx);
        gm(&mut world, "admin_move_to");
        assert!(last_admin_html(&drain(&mut gm_rx)).is_some());
        gm(&mut world, "admin_move_to x 2");
        let pkts = drain(&mut gm_rx);
        assert_eq!(texts(&pkts), vec!["Usage: //move_to <x> <y> <z>"]);
        assert!(last_admin_html(&pkts).is_some());
        gm(&mut world, "admin_move_to 1 2");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Wrong or no Coordinates given."]
        );
        gm(&mut world, "admin_move_to 10  20 30");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["You have been teleported to 10  20 30"]
        );
        assert_eq!(pos(&world, 8302), (10, 20, 35));
    }

    /// `//teleport_character <x> <y> <z>` never moves anyone (Java NPEs on
    /// the `null` GM, which the handler reports); its target guards, a bad
    /// coordinate and the bare form answer too.
    #[test]
    fn teleport_character_never_teleports() {
        let (mut world, ..) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8303, 100);
        let _other = ingame_player_access(&mut world, 2, 8304, 0);
        drain(&mut gm_rx);
        let before = pos(&world, 8304);
        gm(&mut world, "admin_teleport_character 1 2 3");
        assert_eq!(
            ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
            vec![server_packets::sm_ids::INVALID_TARGET]
        );
        world.objects.add_components(&8303, TargetRef(Some(8304)));
        gm(&mut world, "admin_teleport_character 1 2 3");
        assert_eq!(pos(&world, 8304), before, "the target is not moved");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            [
                "Exception during execution of  'admin_teleport_character 1 2 3': java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.actor.Player.sendSysMessage(String)\" because \"activeChar\" is null"
            ]
        );
        gm(&mut world, "admin_teleport_character 1 b 3");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            [
                "Exception during execution of  'admin_teleport_character 1 b 3': java.lang.NumberFormatException: For input string: \"b\""
            ]
        );
        gm(&mut world, "admin_teleport_character 1 2");
        assert!(drain(&mut gm_rx).is_empty(), "a missing one is caught");
        gm(&mut world, "admin_teleport_character");
        let pkts = drain(&mut gm_rx);
        assert_eq!(texts(&pkts), vec!["Wrong or no Coordinates given."]);
        let html = last_admin_html(&pkts).expect("the Teleport Character window");
        assert!(html.contains("The character you will teleport is P8304."));
    }

    /// `//recall`: exactly one argument (`split(" ")` keeps inner empties),
    /// a jailed player is refused, the recalled player is told, and an
    /// unknown name goes to the database.
    #[test]
    fn recall_outcomes() {
        use crate::db::DbCommand;
        let (mut world, _tx, mut db_rx, _link) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8305, 100);
        let mut other_rx = ingame_player_access(&mut world, 2, 8306, 0);
        drain(&mut gm_rx);
        drain(&mut other_rx);
        gm(&mut world, "admin_recall  P8306");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Usage: //recall <playername>"]
        );

        world
            .objects
            .get_component_mut::<Player>(&8306)
            .unwrap()
            .jailed = true;
        gm(&mut world, "admin_recall P8306 ");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Sorry, player P8306 is in Jail."]
        );
        world
            .objects
            .get_component_mut::<Player>(&8306)
            .unwrap()
            .jailed = false;
        gm(&mut world, "admin_recall p8306");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["You have recalled P8306"]);
        assert!(texts(&drain(&mut other_rx)).contains(&"Admin is teleporting you.".to_string()));

        drain_db(&mut db_rx);
        let (x, y, z) = pos(&world, 8305);
        gm(&mut world, "admin_recall Ghost");
        assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            DbCommand::SetOfflinePosition { char_name, x: cx, y: cy, z: cz, .. }
                if char_name == "Ghost" && (*cx, *cy, *cz) == (x, y, z)
        )));
        crate::game_loop::admin::teleport::offline_position_set(
            &mut world,
            1,
            "Ghost",
            (1, 2, 3),
            Some(1),
        );
        crate::game_loop::admin::teleport::offline_position_set(
            &mut world,
            1,
            "Ghost",
            (1, 2, 3),
            Some(0),
        );
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![
                "Player's [Ghost] position is now set to (1,2,3).",
                "Character not found or position unaltered."
            ]
        );
    }

    /// `//go*` with a bad offset is the usage line; `//sendhome` with two
    /// names is its usage line, and an unknown name is THAT_PLAYER_IS_NOT_ONLINE.
    #[test]
    fn go_and_sendhome_usage() {
        let (mut world, ..) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8307, 100);
        drain(&mut gm_rx);
        gm(&mut world, "admin_gonorth x");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Usage: //go<north|south|east|west|up|down> [offset] (default 150)"]
        );
        gm(&mut world, "admin_sendhome a b");
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec!["Usage: //sendhome <playername>"]
        );
        gm(&mut world, "admin_sendhome Nobody");
        assert_eq!(
            ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
            vec![server_packets::sm_ids::THAT_PLAYER_IS_NOT_ONLINE]
        );
    }

    /// `//gmspeed` reports Java's `Double.toString` with the literal `0`
    /// appended: `3` is "[300.00]%".
    #[test]
    fn gmspeed_message_is_java_double() {
        let (mut world, ..) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8308, 100);
        drain(&mut gm_rx);
        gm(&mut world, "admin_gmspeed 3");
        assert!(
            texts(&drain(&mut gm_rx)).contains(&"[P8308] speed is [300.00]% fast.".to_string())
        );
        gm(&mut world, "admin_gmspeed x");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["//gmspeed [0...10]"]);
    }

    /// `//superhaste` parse failures answer the usage line by `sendMessage`.
    #[test]
    fn superhaste_usage() {
        let (mut world, ..) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 8309, 100);
        drain(&mut gm_rx);
        for cmd in ["admin_superhaste", "admin_speed x", "admin_superhaste 2 x"] {
            gm(&mut world, cmd);
            assert_eq!(
                texts(&drain(&mut gm_rx)),
                vec!["Usage: //superhaste <Effect level (0-4)> <Time in seconds>"],
                "{cmd}"
            );
        }
    }
}

/// **`//instancezone_clear` reports Java's exception messages**, and a
/// non-player target makes `//instancezone` show nothing.
#[test]
fn instancezone_failures_follow_java() {
    use crate::model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 7405, 100);
    drain(&mut rx);
    for cmd in [
        "instancezone_clear",
        "instancezone_clear P7405",
        "instancezone_clear P7405 x",
        "instancezone_clear Nobody 136",
    ] {
        on_packet(&mut world, 1, build_admin(cmd));
    }
    let lines: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .filter(|t| !t.starts_with("Usage"))
        .collect();
    assert_eq!(
        lines,
        vec![
            "Failed clearing instance time: null",
            "Failed clearing instance time: null",
            "Failed clearing instance time: For input string: \"x\"",
            "Failed clearing instance time: Cannot invoke \"org.l2jmobius.gameserver.entity.actor.Player.getName()\" because \"player\" is null",
        ]
    );

    super::scan_npc(&mut world, 90001, 7405, 50, 0, 0);
    world.objects.add_components(&7405, TargetRef(Some(90001)));
    on_packet(&mut world, 1, build_admin("instancezone"));
    assert!(drain(&mut rx).is_empty(), "an NPC target shows nothing");
}
