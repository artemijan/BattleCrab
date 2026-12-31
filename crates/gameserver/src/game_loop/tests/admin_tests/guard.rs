use super::*;

#[test]
fn admin_command_ignored_for_non_gm() {
    let (mut world, [mut user_rx]) = admin_world_with([(5002, 0)]);

    gm(&mut world, 1, "serverinfo");
    assert!(
        drain(&mut user_rx).is_empty(),
        "non-GM gets no reply at all"
    );
}

#[test]
fn admin_command_access_denied_for_insufficient_level() {
    let (mut world, [mut rx]) = admin_world_with([(5003, 70)]);

    gm(&mut world, 1, "heal");
    let pkts = drain(&mut rx);
    assert_eq!(
        count_system_messages(&pkts),
        1,
        "single refusal line, command not run"
    );
}

#[test]
fn admin_unknown_and_known_commands_answer_differently() {
    let (mut world, [mut master_rx, mut admin_rx]) = admin_world_with([(5004, 100), (5005, 70)]);

    gm(&mut world, 1, "totally_made_up");
    assert_eq!(
        texts(&drain(&mut master_rx)),
        ["Admin command 'totally_made_up' is not implemented yet."]
    );
    gm(&mut world, 2, "totally_made_up");
    assert_eq!(
        texts(&drain(&mut admin_rx)),
        ["The command 'totally_made_up' does not exist!"]
    );

    gm(&mut world, 1, "fakechat");
    assert_eq!(
        texts(&drain(&mut master_rx)),
        ["Usage: //fakechat playername fpcname message"]
    );
}

#[test]
fn access_level_colors_applied() {
    let (mut world, ..) = admin_world();
    for (level, name_color, title_color) in [(65, 0x12_3456, 0x65_4321), (0, 0x11_1111, 0x22_2222)]
    {
        world
            .data
            .admin
            .insert_level_for_test(data::admin_data::AccessLevel {
                level,
                name_color,
                title_color,
                ..Default::default()
            });
    }
    let mut chr = dummy_char(6001, "Gm");
    chr.access_level = 65;
    let gm = Player::from_char(&world.data, &chr);
    assert_eq!(gm.player.name_color, 0x12_3456);
    assert_eq!(gm.player.title_color, 0x65_4321);

    let user = Player::from_char(&world.data, &dummy_char(6002, "Joe"));
    assert_eq!(user.player.name_color, model::DEFAULT_NAME_COLOR);
    assert_eq!(user.player.title_color, model::DEFAULT_TITLE_COLOR);
}

#[test]
fn a_confirm_dialog_command_runs_once_on_yes_and_never_on_no() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 5005, 100);
    drain(&mut rx);
    let answer = |world: &mut World, answer: i32| {
        let body = dlg_answer_body(server_packets::S1_3_MESSAGE_ID, answer, 0);
        send(world, 1, cop::DLG_ANSWER, body);
    };

    gm(&mut world, 1, "givehero");
    let pkts = drain(&mut rx);
    assert_eq!(pkts.len(), 1, "only the question, nothing ran yet");
    assert_eq!(pkts[0][0], server_packets::opcodes::CONFIRM_DLG);

    answer(&mut world, 1);
    assert_eq!(count_system_messages(&drain(&mut rx)), 1, "ran on yes");
    answer(&mut world, 1);
    assert!(drain(&mut rx).is_empty(), "a second yes has nothing to run");

    gm(&mut world, 1, "givehero");
    drain(&mut rx);
    answer(&mut world, 0);
    assert!(drain(&mut rx).is_empty(), "declined, not run");
    answer(&mut world, 1);
    assert!(drain(&mut rx).is_empty(), "and forgotten");
}

#[test]
fn admin_menu_serves_main_page() {
    let (mut world, mut rx) = gm_with_pages(6431);

    gm(&mut world, 1, "admin");
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("an NpcHtmlMessage was sent");

    let mut r = commons::network::PacketReader::new(&html[1..]);
    assert_eq!(r.read_i32().unwrap(), 0, "admin menu is not NPC-scoped");
    let content = r.read_string().unwrap();
    assert!(
        !content.contains("My text is missing"),
        "main_menu.htm was found"
    );
    assert!(
        content.contains("admin_admin"),
        "menu links back through the admin_ bypass"
    );
}

#[test]
fn user_info_isgm_byte_reflects_access_level() {
    let (mut world, ..) = admin_world();

    // Skips opcode, object id, init size, mask count, mask, relation, block
    // length and the name to reach the isGM byte.
    let isgm_byte = |world: &World, oid: i32, name: &str| -> u8 {
        let view = model::PlayerView::of(&world.objects, oid).unwrap();
        let pkt = network::user_info::user_info(&view, &world.data, &world.cfg.character, 0);
        let off = 1 + 4 + 4 + 2 + 3 + 4 + 2 + 2 + name.encode_utf16().count() * 2;
        pkt[off]
    };

    let _gm = ingame_player_access(&mut world, 1, 6461, 100);
    assert_eq!(
        isgm_byte(&world, 6461, "P6461"),
        1,
        "GM UserInfo enables the //command bar"
    );

    let _user = ingame_player_access(&mut world, 2, 6462, 0);
    assert_eq!(isgm_byte(&world, 6462, "P6462"), 0, "non-GM stays isGM=0");
}

#[test]
fn kill_and_setinvul_land_on_the_targeted_player() {
    let commands: [(&str, fn(&World) -> bool); 2] = [
        ("kill", |w| pvit(w, 7004).dead),
        ("setinvul", |w| w.admin_flags(7004).invul),
    ];
    for (command, landed) in commands {
        let (mut world, ..) = admin_world();
        let _gm_rx = ingame_player_access(&mut world, 1, 7003, 100);
        let _victim_rx = ingame_player_access(&mut world, 2, 7004, 0);
        world.objects.add_components(&7003, TargetRef(Some(7004)));
        assert!(!landed(&world), "{command}: not before");
        gm(&mut world, 1, command);
        assert!(landed(&world), "{command}");
    }
}

#[test]
fn admin_kill_on_a_monster_awards_its_drops() {
    let (mut world, ..) = admin_world();
    world.data.experience =
        data::ExperienceData::from_table(vec![0, 0, 1000, 5000, 20_000], 4).into();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7103, 100);
    drain(&mut gm_rx);

    world.cfg.character.auto_loot = true;
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4300_0000..0x4300_0100;

    let npc_oid = NPC_OID + 41;
    let template_id = 90101;
    let mut template = data::npc_data::default_template(template_id);
    template.type_name = "Monster".into();
    template.level = 1;
    template.exp = 100.0;
    template.sp = 10.0;
    template.drop_list_death = vec![data::npc_data::DropHolder {
        item_id: 57,
        min: 100,
        max: 100,
        chance: 100.0,
        lucky: false,
    }];
    world.data.npc_data.insert_for_test(template);
    // At the GM's feet: a dealer outside `RewardRange` of the corpse gets no
    // reward.
    let gm_pos = *world.position(7103);
    add_test_npc(
        &mut world,
        npc_oid,
        template_id,
        "Monster",
        1,
        gm_pos.x,
        gm_pos.y,
        gm_pos.z,
    );

    // `dummy_char` has no HP, and a dead attacker is skipped by the reward
    // loop.
    {
        let v = world.vitals_mut(7103);
        v.max_hp = 1000;
        v.cur_hp = 1000.0;
        v.dead = false;
    }
    let before = world.player(7103).exp;
    world
        .objects
        .add_components(&7103, TargetRef(Some(npc_oid)));
    gm(&mut world, 1, "kill");

    advance_world(&mut world, 2);

    assert!(nvit(&world, npc_oid).dead, "the monster died");
    let damage_dealt = world
        .objects
        .get_component::<data::model::npc::AggroList>(&npc_oid)
        .and_then(|a| a.0.get(&7103).map(|info| info.damage))
        .unwrap_or(0.0);
    assert!(
        damage_dealt > 0.0,
        "the admin kill registered as damage from the GM"
    );
    let gained = world.player(7103).exp - before;
    assert_eq!(
        gained, 100,
        "the whole exp of the monster, at its own level"
    );
    let adena = world.bag(7103).count_of(57);
    assert!(
        adena >= 100,
        "the guaranteed adena line was auto-looted ({adena})"
    );
}

#[test]
fn admin_kill_without_target_warns() {
    assert_eq!(
        count_system_messages(&gm_told("kill")),
        1,
        "one 'select a target' line"
    );
}

#[test]
fn admin_add_exp_sp_to_character_opens_menu() {
    let (mut world, mut gm_rx) = gm_with_pages(7301);
    world.objects.add_components(&7301, TargetRef(Some(7301)));
    set_progress(&mut world, 7301, 20, 123_456, 789);

    let html = window_of(&mut world, &mut gm_rx, "add_exp_sp_to_character");
    assert_shows(
        &html,
        &[
            (
                "admin_add_exp_sp",
                "the Add/Remove button bypasses are present",
            ),
            ("123456", "the player's xp is filled in"),
            ("789", "the player's sp is filled in"),
        ],
    );
    assert!(
        !html.contains("%xp%") && !html.contains("%sp%"),
        "placeholders substituted"
    );
}

#[test]
fn admin_changelvl_sets_access_and_persists() {
    let (mut world, _db_tx, mut db_rx, _link) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7401, 100);
    let mut victim_rx = ingame_player_access(&mut world, 2, 7402, 0);
    drain(&mut gm_rx);
    drain(&mut victim_rx);

    gm_cmd_confirmed(&mut world, "changelvl P7402 70");
    let p = world.player(7402);
    assert_eq!(p.access_level, 70, "promoted to 70");
    assert!(p.is_gm(&world.data), "now a GM");
    assert_eq!(p.name_color, 0x0F_F000, "tier color applied");
    assert!(
        saved_access_levels(&mut db_rx).contains(&(7402, 70)),
        "access-level UPDATE queued"
    );
}

#[test]
fn admin_gm_deactivates_own_access() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7403, 100);
    drain(&mut gm_rx);
    assert!(world.player(7403).is_gm(&world.data));

    gm(&mut world, 1, "gm");
    let p = world.player(7403);
    assert_eq!(p.access_level, 0, "demoted to user");
    assert!(!p.is_gm(&world.data), "no longer GM");
}

#[test]
fn punishment_console_add_info_remove() {
    use model::punishment::{PunishmentAffect, PunishmentType};
    let (mut world, mut gm_rx, _victim_rx) = gm_and_other_with_pages(7501, 7502);

    gm(&mut world, 1, "punishment");
    let html = served_html(&mut gm_rx).expect("punishment.htm served");
    assert!(
        html.contains("CHAT_BAN") && html.contains("HWID"),
        "type/affect combos substituted, got: {html}"
    );

    let victim_name = world.player(7502).name.clone();
    gm_cmd_confirmed(
        &mut world,
        &format!("punishment_add {victim_name} CHARACTER JAIL 0 testing"),
    );
    assert!(
        world
            .punishments
            .has_punishment("7502", PunishmentAffect::Character, PunishmentType::Jail),
        "the jail punishment is registered under the char id"
    );

    gm(
        &mut world,
        1,
        &format!("punishment info {victim_name} CHARACTER"),
    );
    let html = served_html(&mut gm_rx).expect("punishment-info.htm served");
    assert!(html.contains("JAIL"), "the active jail is listed: {html}");

    gm_cmd_confirmed(
        &mut world,
        &format!("punishment_remove {victim_name} CHARACTER JAIL"),
    );
    assert!(
        !world.punishments.has_punishment(
            "7502",
            PunishmentAffect::Character,
            PunishmentType::Jail
        ),
        "the punishment is lifted"
    );
}

#[test]
fn setcharquest_and_menu_roundtrip() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7821, 100);
    let mut p_rx = ingame_player_access(&mut world, 2, 7822, 0);
    let name = world.player(7822).name.clone();
    drain(&mut gm_rx);
    drain(&mut p_rx);

    gm(
        &mut world,
        1,
        &format!("setcharquest {name} 903 state CREATE"),
    );
    drain(&mut p_rx);
    gm(
        &mut world,
        1,
        &format!("setcharquest {name} Q00903_TheCallOfAntharas cond 3"),
    );
    let to_target = drain(&mut p_rx);
    assert!(
        to_target
            .iter()
            .any(|p| p[0] == server_packets::opcodes::QUEST_LIST),
        "QuestList pushed to the edited player"
    );
    {
        let q = world.comp::<model::components::social::Quests>(7822);
        let st = q.0.get("Q00903_TheCallOfAntharas").expect("state created");
        assert_eq!(st.vars.get("cond").map(String::as_str), Some("3"));
        assert_eq!(st.state, model::quest::state::STARTED);
    }
    drain(&mut gm_rx);
    let pages: [(&str, &str, &[&str]); 3] = [
        (
            "the landing menu",
            "",
            &["Quest Menu for", "admin_charquestmenu"],
        ),
        (
            "the quest list",
            " 3",
            &["Full Quest List", "Q00903_TheCallOfAntharas"],
        ),
        (
            "the quest's editor",
            " Q00903_TheCallOfAntharas",
            &[
                "State: <font color=\"LEVEL\">STARTED",
                "<td>cond</td><td>3</td>",
                "admin_setcharquest",
                "Quest Complete",
            ],
        ),
    ];
    for (page, argument, shown) in pages {
        let command = format!("charquestmenu {name}{argument}");
        let html = window_of(&mut world, &mut gm_rx, &command);
        for text in shown {
            assert!(html.contains(text), "{page} shows {text:?}, got: {html}");
        }
    }

    gm(
        &mut world,
        1,
        &format!("setcharquest {name} Q00903_TheCallOfAntharas state DELETE"),
    );
    assert!(
        !world
            .comp::<model::components::social::Quests>(7822)
            .0
            .contains_key("Q00903_TheCallOfAntharas"),
        "state removed"
    );
}

fn char_info_of(pkts: Vec<Vec<u8>>, oid: i32) -> Option<Vec<u8>> {
    pkts.into_iter()
        .find(|p| p[0] == server_packets::opcodes::CHAR_INFO && char_info_object_id(p) == oid)
}

#[test]
fn a_hidden_gm_is_described_only_to_a_gm() {
    let (mut world, [mut gm_rx, mut watcher_rx, mut player_rx]) =
        admin_world_with([(7911, 100), (7912, 100), (7913, 0)]);
    world.data.root = data::DIST_GAME.to_string();
    gm(&mut world, 1, "hide on");
    drain(&mut gm_rx);
    drain(&mut watcher_rx);
    drain(&mut player_rx);

    visibility::on_enter_world(&world, 3, 7913);
    assert!(
        char_info_of(drain(&mut player_rx), 7911).is_none(),
        "hidden GM not described to a player"
    );
    visibility::on_enter_world(&world, 2, 7912);
    assert!(
        char_info_of(drain(&mut watcher_rx), 7911).is_some(),
        "a GM observer is described the hidden GM"
    );
}

#[test]
fn a_hidden_gm_reaches_gms_with_the_invisible_variant_and_the_party_plainly() {
    use data::model::skill::abnormal::STEALTH_CLIENT_ID;
    const INVISIBLE_TITLE: &str = "Invisible\0";
    let (mut world, [mut gm_rx, mut watcher_rx, mut mate_rx]) =
        admin_world_with([(7921, 100), (7922, 100), (7923, 0)]);
    world.data.root = data::DIST_GAME.to_string();
    make_party(&mut world, &[7921, 7923], LootRule::FindersKeepers);
    world.player_mut(7921).title = String::new();
    gm(&mut world, 1, "hide on");
    drain(&mut gm_rx);
    drain(&mut watcher_rx);
    drain(&mut mate_rx);

    visibility::on_enter_world(&world, 2, 7922);
    let seen_by_gm =
        char_info_of(drain(&mut watcher_rx), 7921).expect("a GM is described the hidden GM");
    assert!(
        contains_utf16(&seen_by_gm, INVISIBLE_TITLE),
        "the GM variant's title"
    );
    let plain = visibility::char_info_bytes(&world, 7921, false).unwrap();
    assert_eq!(seen_by_gm.len(), plain.len() + "Invisible".len() * 2 + 2);
    let stealth_at = seen_by_gm.len() - 3 - 2;
    assert_eq!(
        seen_by_gm[stealth_at..stealth_at + 2],
        STEALTH_CLIENT_ID.to_le_bytes(),
        "STEALTH appended to the abnormal list"
    );

    visibility::on_enter_world(&world, 3, 7923);
    let seen_by_mate =
        char_info_of(drain(&mut mate_rx), 7921).expect("the party still sees its hidden member");
    assert!(
        !contains_utf16(&seen_by_mate, INVISIBLE_TITLE),
        "the party gets the plain packet"
    );
}

#[test]
fn a_hidden_gms_own_user_info_titles_them_invisible() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let _gm_rx = ingame_player_access(&mut world, 1, 7931, 100);
    let title = |world: &World| -> bool {
        let v = crate::game_loop::character::player_info::player_view(world, 7931).unwrap();
        let pkt = network::user_info::user_info(&v, &world.data, &world.cfg.character, 0);
        let marker: Vec<u8> = "[Invisible]"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        pkt.windows(marker.len()).any(|w| w == marker.as_slice())
    };
    assert!(!title(&world), "visible: the own title");
    gm(&mut world, 1, "hide on");
    assert!(title(&world), "hidden: [Invisible]");
}

#[test]
fn premium_commands_use_the_target_when_no_account_is_given() {
    let (mut world, ..) = admin_world();
    world.cfg.premium.enabled = true;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7403, 100);
    let _victim = ingame_player_access(&mut world, 2, 7404, 0);
    drain(&mut gm_rx);
    let account = world.player(7404).account.clone();
    world.objects.add_components(&7403, TargetRef(Some(7404)));

    gm_cmd_confirmed(&mut world, "premium_add1");
    assert!(
        crate::game_loop::admin::premium::has_premium_status(&world, 7404),
        "the targeted character's account ({account}) got the premium month"
    );
}

#[test]
fn granting_commands_ask_before_acting() {
    for command in [
        "changelvl P7452 70",
        "create_item 57 5",
        "sethero",
        "setclass 1",
    ] {
        let (mut world, _db_tx, mut db_rx, _link) = admin_world();
        let mut gm_rx = ingame_player_access(&mut world, 1, 7451, 100);
        let _pl = ingame_player_access(&mut world, 2, 7452, 0);
        world.objects.add_components(&7451, TargetRef(Some(7452)));
        drain(&mut gm_rx);
        drain_db(&mut db_rx);
        gm(&mut world, 1, command);
        let sent = drain(&mut gm_rx);
        assert_eq!(sent.len(), 1, "{command}: only the question");
        assert_eq!(
            sent[0][0],
            server_packets::opcodes::CONFIRM_DLG,
            "{command}"
        );
        let p = world.player(7452);
        assert_eq!((p.access_level, p.class_id, p.is_hero), (0, 0, false));
        assert!(drain_db(&mut db_rx).is_empty(), "{command}: nothing saved");
    }
}
