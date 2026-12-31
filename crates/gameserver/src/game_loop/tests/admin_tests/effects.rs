use super::*;

#[test]
fn gm_startup_applies_invul_and_invisible() {
    let (mut world, ..) = admin_world();
    world.data.gm.startup_invulnerable = true;
    world.data.gm.startup_invisible = true;

    let _rx = gm_enters(&mut world, 6411);
    admin::apply_gm_startup(&mut world, 1, 6411);

    let f = *world.comp::<AdminFlags>(6411);
    assert!(f.invul, "GMStartupInvulnerable applied");
    assert!(f.hidden, "GMStartupInvisible applied");
    assert!(!f.silence && !f.diet, "unset startup flags stay off");
}

#[test]
fn gm_startup_builder_hide_short_circuits() {
    let (mut world, ..) = admin_world();
    world.data.gm.startup_builder_hide = true;
    world.data.gm.startup_invulnerable = true;
    world.data.gm.startup_diet_mode = true;

    let mut rx = gm_enters(&mut world, 6421);
    admin::apply_gm_startup(&mut world, 1, 6421);

    let f = *world.comp::<AdminFlags>(6421);
    assert!(f.hidden, "builder hide set");
    assert!(f.invul, "setHiding makes the GM invulnerable");
    assert!(!f.diet, "GMStartupDietMode is below the break");
    assert_eq!(
        count_system_messages(&drain(&mut rx)),
        3,
        "three builder notices"
    );

    world.data.gm.startup_builder_hide = false;
    let _rx = ingame_player_access(&mut world, 2, 6422, 100);
    admin::apply_gm_startup(&mut world, 2, 6422);
    assert!(world.admin_flags(6422).diet, "GMStartupDietMode applied");
}

#[test]
fn admin_silence_toggles_refusal_mode() {
    let (mut world, mut rx) = gm_with_pages(6471);

    gm(&mut world, 1, "silence");
    let pkts = drain(&mut rx);
    assert!(world.comp::<AdminFlags>(6471).silence, "silence on");
    assert!(has_system_message(&pkts, 177), "MESSAGE_REFUSAL_MODE");
    assert_eq!(
        etc_status_mask(&pkts).map(|m| m & 1),
        Some(1),
        "EtcStatusUpdate refusal bit set"
    );

    gm(&mut world, 1, "silence");
    let pkts = drain(&mut rx);
    assert!(!world.comp::<AdminFlags>(6471).silence, "silence off");
    assert!(has_system_message(&pkts, 178), "MESSAGE_ACCEPTANCE_MODE");
    assert_eq!(
        etc_status_mask(&pkts).map(|m| m & 1),
        Some(0),
        "EtcStatusUpdate refusal bit cleared"
    );
}

#[test]
fn admin_gmspeed_sets_move_multiplier() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7103, 100);
    drain(&mut gm_rx);
    let speeds = |world: &crate::game_loop::world::World| *world.comp::<Speeds>(7103);
    let base = speeds(&world).base_run_spd;

    gm(&mut world, 1, "gmspeed 3");
    assert_eq!(
        speeds(&world).run_spd,
        base * 3.0,
        "template base × the argument"
    );
    assert_eq!(speeds(&world).move_multiplier, 1.0);

    gm(&mut world, 1, "gmspeed 1");
    assert_eq!(
        speeds(&world).run_spd,
        base,
        "//gmspeed 1 is the template speed"
    );
    assert!(
        drain(&mut gm_rx).iter().any(|p| p[0] == 0x32),
        "UserInfo (0x32) rebroadcast"
    );

    gm(&mut world, 1, "gmspeed 0");
    assert!(
        world
            .comp::<data::model::components::stats::StatModifiers>(7103)
            .fixed
            .is_empty(),
        "boost 0 removes the fixed values"
    );
}

fn with_running_template(world: &mut World) {
    let mut template = cast_test_template();
    template.base_run_spd = 115;
    template.hp_table = vec![100.0; 90];
    template.mp_table = vec![100.0; 90];
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![template]).into();
}

#[test]
fn admin_gmspeed_rejects_out_of_range() {
    let (mut world, ..) = admin_world();
    with_running_template(&mut world);
    let mut gm_rx = ingame_player_access(&mut world, 1, 7107, 100);
    let run_spd = |world: &World| world.comp::<Speeds>(7107).run_spd;
    gm(&mut world, 1, "gmspeed 3");
    let tripled = run_spd(&world);
    assert_eq!(tripled, 345.0, "a value in range applies");
    drain(&mut gm_rx);

    for arg in ["99", "-1", "fast"] {
        gm(&mut world, 1, &format!("gmspeed {arg}"));
        let lines: Vec<String> = drain(&mut gm_rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .collect();
        assert_eq!(lines, ["//gmspeed [0...10]"], "usage line for {arg}");
        assert_eq!(run_spd(&world), tripled, "unchanged by {arg}");
    }
}

#[test]
fn admin_hide_shows_the_gm_stealth_and_others_nobody() {
    use server_packets::opcodes::{CHAR_INFO, DELETE_OBJECT};
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7901, 100);
    let mut obs_rx = ingame_player_access(&mut world, 2, 7902, 0);
    for (command, hidden) in [("hide on", true), ("hide off", false)] {
        drain(&mut gm_rx);
        drain(&mut obs_rx);
        gm(&mut world, 1, command);
        assert_eq!(world.comp::<AdminFlags>(7901).hidden, hidden, "{command}");
        assert_eq!(
            ave_effect_count(&drain(&mut gm_rx)),
            Some(i32::from(hidden)),
            "{command}: STEALTH is there only while hidden"
        );
        let seen = drain(&mut obs_rx);
        assert_eq!(
            seen.iter().any(|p| is_for(p, DELETE_OBJECT, 7901)),
            hidden,
            "{command}: DeleteObject to the observer"
        );
        assert_eq!(
            has_opcode(&seen, CHAR_INFO),
            !hidden,
            "{command}: CharInfo to the observer"
        );
    }
}

#[test]
fn admin_superhaste_applies_and_persists() {
    use model::components::skills::Buffs;
    use model::components::stats::Speeds;
    let (mut world, ..) = admin_world();
    // Needs the full datapack: Super Haste drains MP each tick, and with no
    // player templates max MP is 0 and the toggle cancels.
    world.data = dist::game_data_owned();
    let _gm_rx = gm_enters(&mut world, 8202);

    let base_spd = world.comp::<Speeds>(8202).run_spd;
    gm(&mut world, 1, "superhaste 2");

    let buff = world
        .comp::<Buffs>(8202)
        .0
        .iter()
        .find(|b| b.skill_id == 7029);
    let buff = buff.expect("super-haste buff applied");
    assert_eq!(buff.expires_at_tick, u64::MAX, "toggle buff is permanent");
    assert!(
        world.comp::<Speeds>(8202).run_spd > base_spd,
        "run speed increased"
    );

    world.tick += 100;
    apply_due_tasks(&mut world);
    assert!(
        abnormal::has_buff(&world, 8202, 7029),
        "still active after ticks"
    );

    gm(&mut world, 1, "superhaste 0");
    assert!(
        !abnormal::has_buff(&world, 8202, 7029),
        "cleared by level 0"
    );
}

#[test]
fn client_move_multiplier_tracks_speed_buffs() {
    use model::components::stats::Speeds;
    let mut s = Speeds {
        run_spd: 167.0,
        walk_spd: 90.0,
        swim_run_spd: 0.0,
        swim_walk_spd: 0.0,
        move_multiplier: 1.0,
        base_run_spd: 132.0,
        base_walk_spd: 88.0,
        base_swim_run_spd: 50.0,
        base_swim_walk_spd: 50.0,
        running: true,
        swimming: false,
        swamp_multiplier: 1.0,
    };
    assert!((s.client_move_multiplier() - 167.0 / 132.0).abs() < 1e-9);
    s.run_spd = 668.0;
    assert!((s.client_move_multiplier() - 668.0 / 132.0).abs() < 1e-9);
    s.run_spd = 167.0;
    s.move_multiplier = 4.0;
    assert!((s.client_move_multiplier() - 167.0 * 4.0 / 132.0).abs() < 1e-9);
    s.base_run_spd = 0.0;
    assert_eq!(s.client_move_multiplier(), 1.0);
}

#[test]
fn client_atk_speed_multiplier_tracks_haste() {
    use model::components::stats::CombatStats;
    let mut c = CombatStats {
        p_atk_spd: 300,
        ..Default::default()
    };
    assert!((c.client_atk_speed_multiplier() - 300.0 / 333.0).abs() < 1e-9);
    c.p_atk_spd = 1200;
    assert!((c.client_atk_speed_multiplier() - 1200.0 / 333.0).abs() < 1e-9);
}

#[test]
fn admin_social_gestures_for_the_gm_or_those_in_the_radius() {
    const GM: i32 = 8803;
    const NEARBY: i32 = 8804;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, GM, 100);
    let mut other_rx = ingame_player_access(&mut world, 2, NEARBY, 0);
    let spot = at(&world, GM);
    stand(&mut world, NEARBY, spot);
    let mut gestures = |command: &str, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        gm(&mut world, 1, command);
        let pkts = drain(rx);
        let int = |p: &[u8], o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
        let seen: Vec<(i32, i32)> = pkts
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::SOCIAL_ACTION)
            .map(|p| (int(p, 1), int(p, 5)))
            .collect();
        (seen, count_system_messages(&pkts))
    };

    assert_eq!(gestures("social 3", &mut gm_rx).0, [(GM, 3)]);
    let (seen, messages) = gestures("social 1", &mut gm_rx);
    assert!(seen.is_empty(), "no gesture for an out-of-range action");
    assert!(messages >= 1, "NOTHING_HAPPENED sent");
    let (seen, _) = gestures("social 3 500", &mut other_rx);
    assert!(
        seen.contains(&(NEARBY, 3)),
        "the nearby player got the gesture: {seen:?}"
    );
}

#[test]
fn admin_earthquake_broadcasts() {
    let (mut world, [mut gm_rx]) = admin_world_with([(8805, 100)]);

    gm(&mut world, 1, "earthquake 20 10");
    let quake = drain(&mut gm_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::EARTHQUAKE)
        .expect("Earthquake broadcast");
    assert_eq!(quake[13..17], 20i32.to_le_bytes(), "intensity");
    assert_eq!(quake[17..21], 10i32.to_le_bytes(), "duration");
}

#[test]
fn admin_atmosphere_broadcasts_to_all() {
    let (mut world, _gm_rx, mut other_rx) = with_gm_and_other(8806, 8807);

    gm(&mut world, 1, "atmosphere sky day 0");
    assert!(
        has_opcode(&drain(&mut other_rx), server_packets::opcodes::SUN_RISE),
        "SunRise reached an unrelated online player"
    );
}

#[test]
fn admin_play_sound_plays() {
    let pkts = gm_told("play_sound ItemSound.quest_middle");
    assert!(
        has_opcode(&pkts, server_packets::opcodes::PLAY_SOUND),
        "PlaySound sent"
    );
    assert!(count_system_messages(&pkts) >= 1, "confirmation line");
}

#[test]
fn admin_effect_and_its_menu_button_broadcast_the_msu() {
    const GM: i32 = 8809;
    const USAGE: &str = "Usage: //effect skill [level | level hittime]";
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, GM, 100);
    for (command, casts, panel) in [
        ("effect 1177 1 1", true, false),
        ("effect_menu 1177 1 1", true, true),
        ("effect_menu", false, true),
    ] {
        drain(&mut gm_rx);
        gm(&mut world, 1, command);
        let pkts = drain(&mut gm_rx);
        let casters: Vec<i32> = pkts
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
            .map(|p| i32::from_le_bytes(p[5..9].try_into().unwrap()))
            .collect();
        let expected = Vec::from_iter(casts.then_some(GM));
        assert_eq!(casters, expected, "{command}: the GM is the source");
        assert_eq!(
            pkts.iter()
                .filter_map(|p| sysmsg_text(p))
                .any(|t| t == USAGE),
            !casts,
            "{command}: the usage line"
        );
        assert_eq!(
            last_admin_html(&pkts).is_some_and(|h| h.contains("Effects Menu")),
            panel,
            "{command}: the panel comes back so the GM can keep clicking"
        );
    }
}

#[test]
fn admin_ave_abnormal_toggles_a_pinned_visual() {
    use crate::game_loop::skills::abnormal::visual_effects;

    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 6481, 100);
    drain(&mut rx);

    assert!(
        visual_effects(&world, 6481).is_empty(),
        "nothing pinned to begin with"
    );

    gm(&mut world, 1, "ave_abnormal BIG_HEAD");
    assert!(visual_effects(&world, 6481).contains(&14), "pinned on");
    drain(&mut rx);

    gm(&mut world, 1, "ave_abnormal BIG_HEAD");
    assert!(!visual_effects(&world, 6481).contains(&14), "pinned off");
    drain(&mut rx);

    gm(&mut world, 1, "ave_abnormal NOT_REAL");
    assert!(
        visual_effects(&world, 6481).is_empty(),
        "an unknown effect name is rejected"
    );
}

#[test]
fn admin_setteam_sets_the_aura_color() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 6491, 100);
    world.objects.add_components(&6491, TargetRef(Some(6491)));
    drain(&mut rx);

    gm(&mut world, 1, "setteam blue");
    assert_eq!(world.player(6491).team, 1);

    gm(&mut world, 1, "setteam red");
    assert_eq!(world.player(6491).team, 2);

    gm(&mut world, 1, "setteam purple");
    assert_eq!(world.player(6491).team, 2, "bad color leaves it");

    gm(&mut world, 1, "setteam none");
    assert_eq!(world.player(6491).team, 0);
}

#[test]
fn admin_para_blocks_and_shows_until_unpara() {
    use crate::game_loop::skills::abnormal::{
        is_blocked_from_actions, is_movement_disabled, visual_effects,
    };
    const VICTIM: i32 = 7602;
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let _gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    let mut victim_rx = ingame_player_access(&mut world, 2, VICTIM, 0);
    world.objects.add_components(&7601, TargetRef(Some(VICTIM)));
    assert!(!is_blocked_from_actions(&world, VICTIM));

    for (para, unpara) in [("para", "unpara"), ("para_menu", "unpara_menu")] {
        drain(&mut victim_rx);
        gm(&mut world, 1, para);
        assert!(is_blocked_from_actions(&world, VICTIM), "{para}: actions");
        assert!(is_movement_disabled(&world, VICTIM), "{para}: and movement");
        assert!(
            visual_effects(&world, VICTIM).contains(&11),
            "{para}: PARALYZE visual pinned"
        );
        let pkts = drain(&mut victim_rx);
        assert!(
            has_opcode(&pkts, server_packets::opcodes::STOP_MOVE),
            "{para}: `startParalyze`'s `stopMove(null)` broadcasts StopMove"
        );
        assert_eq!(
            ave_effect_count(&pkts),
            Some(1),
            "{para}: the player is told about the one visual effect on them"
        );

        gm(&mut world, 1, unpara);
        assert!(!is_blocked_from_actions(&world, VICTIM), "{unpara}");
        assert!(
            !visual_effects(&world, VICTIM).contains(&11),
            "{unpara}: visual unpinned"
        );
        assert_eq!(
            ave_effect_count(&drain(&mut victim_rx)),
            Some(0),
            "{unpara}: and about it going away"
        );
    }
}

#[test]
fn admin_settargetable_blocks_selection() {
    let (mut world, _rx, _rx2) = gm_and_other_with_pages(6493, 6494);

    let click_gm = action_body(6493, 0);
    let selected = |world: &World| world.comp::<TargetRef>(6494).0;
    handle_action(&mut world, 2, &click_gm);
    assert_eq!(selected(&world), Some(6493), "targetable by default");
    set_target(&mut world, 2, 6494, None);

    gm(&mut world, 1, "settargetable");
    handle_action(&mut world, 2, &click_gm);
    assert_eq!(selected(&world), None, "untargetable GM can't be selected");

    gm(&mut world, 1, "settargetable");
    handle_action(&mut world, 2, &click_gm);
    assert_eq!(selected(&world), Some(6493), "toggled back");
}

#[test]
fn admin_invis_menu_hides_and_reserves_panel() {
    let (mut world, mut gm_rx, mut obs_rx) = gm_and_other_with_pages(7101, 7102);
    world.objects.add_components(&7102, TargetRef(Some(7101)));

    gm(&mut world, 1, "invis_menu");
    assert!(
        world.admin_flags(7101).hidden,
        "GM hidden after the Invis button"
    );
    let obs = drain(&mut obs_rx);
    assert!(
        has_opcode(&obs, server_packets::opcodes::TARGET_UNSELECTED),
        "observer's selection dropped"
    );
    assert!(
        has_opcode(&obs, server_packets::opcodes::DELETE_OBJECT),
        "GM removed from the observer's client"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .any(|h| h.contains("admin_invis_menu")),
        "gm_menu.htm re-served to keep the panel up"
    );

    crate::game_loop::character::player_info::broadcast_user_info(&mut world, 7101);
    assert!(
        !has_opcode(&drain(&mut obs_rx), server_packets::opcodes::CHAR_INFO),
        "no CharInfo leak to the observer while hidden"
    );

    gm(&mut world, 1, "invis_menu");
    assert!(
        !world.comp::<AdminFlags>(7101).hidden,
        "second press unhides"
    );
    assert!(
        has_opcode(&drain(&mut obs_rx), server_packets::opcodes::CHAR_INFO),
        "CharInfo re-sent to the observer on unhide"
    );
}

#[test]
fn vis_and_invis_are_sets_not_toggles() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7111, 100);
    drain(&mut gm_rx);
    let hidden = |world: &World| world.admin_flags(7111).hidden;

    gm(&mut world, 1, "vis");
    assert!(!hidden(&world), "//vis while visible stays visible");

    gm(&mut world, 1, "invis");
    assert!(hidden(&world), "//invis hides");
    gm(&mut world, 1, "invis");
    assert!(hidden(&world), "//invis is idempotent");

    gm(&mut world, 1, "visible");
    assert!(!hidden(&world), "//visible unhides");
}

#[test]
fn setinvis_toggles_the_targeted_player() {
    let (mut world, _gm_rx, _victim_rx) = with_gm_targeting(7121, 7122);

    gm(&mut world, 1, "setinvis");
    assert!(
        world.admin_flags(7122).hidden,
        "the targeted player is hidden"
    );
    assert!(
        !world.admin_flags(7121).hidden,
        "the GM themself stays visible"
    );

    world.objects.add_components(&7121, TargetRef(Some(7122)));
    gm(&mut world, 1, "setinvis");
    assert!(
        !world.admin_flags(7122).hidden,
        "and the second time shows them again"
    );
}

#[test]
fn ave_abnormal_without_args_serves_the_numbered_effect_pages() {
    let (mut world, mut rx) = gm_with_pages(7501);
    let mut page = |command: &str| {
        gm(&mut world, 1, command);
        served_html(&mut rx).expect("the menu html is served")
    };

    let page0 = page("ave_abnormal");
    assert!(
        page0.contains("Abnormal Visual Effects"),
        "ave_abnormal.htm was loaded"
    );
    assert!(
        page0.contains("bypass admin_ave_abnormal STUN") && page0.contains("STUN(7)"),
        "each effect is a button that re-enters the command by name"
    );
    assert!(
        !page0.contains("bypass admin_ave_abnormal YOGI\""),
        "YOGI sits at enum index 100, so it opens page 2 (100 per page)"
    );
    // 206 effects at 100 per page make 3 pages; the links carry a bare page
    // number.
    assert!(
        page0.contains("<td>1</td>"),
        "the current page is plain text, not a button: {page0}"
    );
    for (index, shown) in [(1, 2), (2, 3)] {
        assert!(
            page0.contains(&format!(
                "<button action=\"bypass -h admin_ave_abnormal {index}\" value=\"{shown}\" "
            )),
            "page {shown} is a numbered button"
        );
    }
    assert!(
        !page0.contains("admin_ave_abnormal 3"),
        "no link past the last page (index 2)"
    );
    assert!(
        !page0.contains("Page: 1/") && !page0.contains("value=\"Last\""),
        "not the next/prev strip"
    );
    // The fullest page must stay under the ~17k the client chokes on.
    assert!(
        page0.len() < 17_000,
        "page html is {} chars — over the client's limit",
        page0.len()
    );

    let page1 = page("ave_abnormal 1");
    assert!(
        page1.contains("bypass admin_ave_abnormal YOGI\""),
        "page 2 holds the next 100 effects"
    );
    assert!(
        !page1.contains("bypass admin_ave_abnormal STUN"),
        "and not the first page's"
    );
    assert_shows(
        &page("ave_abnormal 2"),
        &[
            (
                "bypass admin_ave_abnormal BR_Y_3_ACCESSORY_NECKRACE",
                "the last page holds the tail of the enum",
            ),
            ("<td>3</td>", "its own number is plain text"),
            ("admin_ave_abnormal 0", "and it pages back to the first"),
        ],
    );

    world.objects.add_components(&7501, TargetRef(Some(7501)));
    gm(&mut world, 1, "ave_abnormal AURA_BUFF");
    assert!(
        abnormal::visual_effects(&world, 7501).contains(&57),
        "clicking a button applies the effect"
    );
}

#[test]
fn effects_panel_menu_commands_reserve_their_pages() {
    const ROOT: &str = data::DIST_GAME;
    let (mut world, ..) = admin_world();
    world.data.root = ROOT.to_string();
    let mut rx = ingame_player_access(&mut world, 1, 7510, 100);
    world.objects.add_components(&7510, TargetRef(Some(7510)));
    drain(&mut rx);

    for (cmd, title) in [
        ("social_menu 2", "Social Menu"),
        ("effect_menu", "Effects Menu"),
        ("para_menu", "Effects Menu"),
        ("unpara_menu", "Effects Menu"),
        ("para_all_menu", "Effects Menu"),
        ("unpara_all_menu", "Effects Menu"),
        ("earthquake_menu 20 10", "Effects Menu"),
        ("transform_menu", "Transform"),
    ] {
        let page = window_of(&mut world, &mut rx, cmd);
        assert!(page.contains(title), "{cmd} opens {title}, got: {page}");
    }
    gm(&mut world, 1, "para");
    assert!(
        drain(&mut rx)
            .iter()
            .find_map(|p| decode_npc_html(p))
            .is_none(),
        "the bare command sends no html, as in Java"
    );
}

#[test]
fn admin_gmspeed_scales_a_targeted_npc() {
    use model::components::stats::Speeds;
    let (mut world, ..) = admin_world();
    with_running_template(&mut world);
    let mut gm_rx = ingame_player_access(&mut world, 1, 7110, 100);
    scan_npc(&mut world, NPC_OID, 7110, 50, 0, 0);
    world
        .objects
        .add_components(&7110, TargetRef(Some(NPC_OID)));
    drain(&mut gm_rx);

    let base_run = world.comp::<Speeds>(NPC_OID).base_run_spd;
    let gm_run = |world: &World| world.comp::<Speeds>(7110).run_spd;
    let gm_before = gm_run(&world);
    assert!(gm_before > 0.0, "the GM has a speed to lose");
    gm(&mut world, 1, "gmspeed 5");
    assert_eq!(
        world
            .objects
            .get_component::<model::components::stats::GmSpeedFixed>(&NPC_OID)
            .map(|g| g.0),
        Some(5.0),
        "the NPC target is scaled"
    );
    assert_eq!(
        world.comp::<Speeds>(NPC_OID).run_spd,
        base_run * 5.0,
        "its run speed fixed at template base × 5"
    );
    assert_eq!(gm_run(&world), gm_before, "and the GM is left alone");
}
