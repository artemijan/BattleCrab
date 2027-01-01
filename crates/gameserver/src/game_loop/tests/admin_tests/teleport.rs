use super::*;

#[test]
fn admin_teleport_moves_gm_to_coords() {
    let (mut world, [mut gm_rx]) = admin_world_with([(7104, 100)]);

    gm(&mut world, 1, "teleport 100 200 300");
    assert_eq!(
        at(&world, 7104),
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

#[test]
fn admin_recall_brings_player_to_gm() {
    let (mut world, _gm_rx, _other_rx) = with_gm_and_other(7105, 7106);
    set_teleport_scatter(&mut world, 0);

    set_position(&mut world, 7105, (500, 600, 700));
    gm(&mut world, 1, "recall P7106");
    assert_eq!(
        at(&world, 7106),
        (500, 600, 705),
        "recalled to GM position + 5 collision adjustment"
    );
}

#[test]
fn admin_goto_char_menu_uses_the_named_character_not_the_target() {
    let (mut world, _gm_rx, _other_rx) = with_gm_and_other(7305, 7306);
    set_teleport_scatter(&mut world, 0);

    set_position(&mut world, 7306, (1500, 1600, 1700));
    assert!(
        world
            .objects
            .get_component::<TargetRef>(&7305)
            .is_none_or(|t| t.0.is_none()),
        "GM has no target selected"
    );
    gm(&mut world, 1, "goto_char_menu P7306");
    assert_eq!(
        at(&world, 7305),
        (1500, 1600, 1705),
        "GM teleported to the named character (+5 collision adjustment)"
    );

    set_position(&mut world, 7306, (2500, 2600, 2700));
    world.objects.add_components(&7305, TargetRef(Some(7305)));
    gm(&mut world, 1, "goto_char_menu P7306");
    assert_eq!(
        at(&world, 7305),
        (2500, 2600, 2705),
        "the name argument beats the GM's own selection"
    );
}

#[test]
fn admin_gonorth_moves_gm() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8909, 100);
    drain(&mut gm_rx);
    let y0 = world.position(8909).y;
    gm(&mut world, 1, "gonorth 200");
    assert_eq!(world.position(8909).y, y0 - 200);
}

#[test]
fn teleto_mode_words_arm_the_click_to_move_latch() {
    use data::enums::AdminTeleportType;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8921, 100);
    drain(&mut gm_rx);
    let mode = |w: &World| w.player(8921).tele_mode;

    assert_eq!(mode(&world), AdminTeleportType::Normal, "off by default");

    gm(&mut world, 1, "instant_move");
    assert_eq!(mode(&world), AdminTeleportType::Demonic);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1, "ready line");

    gm(&mut world, 1, "teleto sayune");
    assert_eq!(mode(&world), AdminTeleportType::Sayune);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1);

    gm(&mut world, 1, "teleto charge");
    assert_eq!(mode(&world), AdminTeleportType::Charge);
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1);

    gm(&mut world, 1, "teleto end");
    assert_eq!(mode(&world), AdminTeleportType::Normal, "disarmed");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        0,
        "Java's `admin_teleto end` arm sends no line"
    );
}

#[test]
fn bare_teleto_does_nothing() {
    use data::enums::AdminTeleportType;
    let (mut world, mut gm_rx, _other_rx) = with_gm_and_other(8922, 8923);
    set_position(&mut world, 8923, (2500, 2600, 2700));
    world.objects.add_components(&8922, TargetRef(Some(8923)));
    let start = *world.position(8922);

    gm(&mut world, 1, "teleto");
    let pos = *world.position(8922);
    assert_eq!((pos.x, pos.y), (start.x, start.y), "nobody moved");
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 0, "no line");
    assert_eq!(
        world.player(8922).tele_mode,
        AdminTeleportType::Normal,
        "no latch armed"
    );
}

#[test]
fn admin_walk_walks_instead_of_teleporting() {
    use model::components::space::Movement;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8924, 100);
    set_running(&mut world, 8924, 120.0);
    set_position(&mut world, 8924, (1000, 1000, 0));
    drain(&mut gm_rx);

    gm(&mut world, 1, "walk 1300 1000 0");

    assert!(
        world.objects.has_component::<Movement>(&8924),
        "a walk is in flight"
    );
    assert_eq!(
        world.position(8924).x,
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

#[test]
fn debug_panel_movement_toggle_draws_walk_line() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = gm_enters(&mut world, 7961);
    set_running(&mut world, 7961, 100.0);

    gm(&mut world, 1, "debug movement on");
    drain(&mut gm_rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    world.position_mut(7961).x += 100;
    advance_ticks(&mut world, 3);
    assert!(
        drain(&mut gm_rx).iter().any(|p| is_ex(p, 0x11)),
        "movement line drawn while walking"
    );
}

#[test]
fn goto_char_reopens_the_page_except_on_an_unresolved_target() {
    use model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    let mut gm_rx = gm_enters(&mut world, 7811);

    world.objects.add_components(&7811, TargetRef(Some(7811)));
    gm(&mut world, 1, "goto_char_menu");
    let pkts = drain(&mut gm_rx);
    assert_eq!(count_system_messages(&pkts), 0, "no reply");
    assert!(!has_admin_html(&pkts), "no char-manage page");

    gm(&mut world, 1, "goto_char_menu Nobody");
    let pkts = drain(&mut gm_rx);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE
        ),
        "THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE"
    );
    assert!(!has_admin_html(&pkts), "no char-manage page");

    gm(&mut world, 1, "goto_char_menu P7811");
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
        "the self-target refusal still re-opens charmanage.htm"
    );
}

#[test]
fn admin_teleportto_moves_the_gm_to_a_named_player() {
    let (mut world, ..) = admin_world();
    set_teleport_scatter(&mut world, 0);
    let mut gm_rx = ingame_player_access(&mut world, 1, 7120, 100);
    let _target_rx = ingame_player(&mut world, 2, 7121, 50_000, 60_000, -3000);
    {
        let p = world.player_mut(7121);
        p.name = "Wanda".into();
    }
    let gm_pos = |w: &World| {
        let p = w.position(7120);
        (p.x, p.y)
    };
    let start = gm_pos(&world);
    drain(&mut gm_rx);

    // A self-teleport moves nothing, so the system message id is the only sign
    // the guard fired.

    gm(&mut world, 1, "teleportto Nobody");
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::INVALID_TARGET],
        "an unknown name answers INVALID_TARGET"
    );
    assert_eq!(gm_pos(&world), start, "and moves nothing");

    let gm_name = world.player(7120).name.clone();
    gm(&mut world, 1, &format!("teleportto {gm_name}"));
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF],
        "targeting yourself is refused — and refusing is only observable here, \
         since teleporting to yourself would not move you"
    );
    assert_eq!(gm_pos(&world), start, "still put");

    gm(&mut world, 1, "teleportto Wanda");
    assert_eq!(
        gm_pos(&world),
        (50_000, 60_000),
        "the GM is moved onto the named player"
    );
}

#[test]
fn admin_instancezone_draws_the_reuse_page_for_a_named_player() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 7403, 100);
    let mut victim_rx = ingame_player_access(&mut world, 2, 7404, 0);
    drain(&mut rx);

    let page = window_of(&mut world, &mut rx, "instancezone P7404");
    assert!(page.contains("Character Instances"));
    assert!(
        page.contains("Instances for P7404"),
        "the named player is the subject, not the GM"
    );

    gm(&mut world, 1, "instancezone Nobody");
    let pkts = drain(&mut rx);
    assert!(last_admin_html(&pkts).is_none());
    assert_eq!(count_system_messages(&pkts), 2, "not-online + usage");

    drain(&mut victim_rx);
    gm(&mut world, 1, "instancezone_clear P7404 136");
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
