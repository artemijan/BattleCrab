//! The admin commands about the world: teleports, doors, geodata, zones,
//! shops, instances, the packet forge, server reports.

use super::admin_player_commands_tests::{
    GM, PL, aim, gm_and_player, gm_answer, gm_cmd, gm_cmd_confirmed,
};
use super::*;

use network::server_packets::opcodes::NPC_HTML_MESSAGE;
use network::server_packets::sm_ids;

/// [`gm_and_player`] with the player at (5000, 5000, 0).
fn gm_and_far_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, db, gm, pl) = gm_and_player();
    set_position(&mut world, PL, (5000, 5000, 0));
    (world, db, gm, pl)
}

/// A recall was told to both sides, and the player stands at `spot`.
#[track_caller]
fn assert_recalled(
    world: &World,
    gm: &mut UnboundedReceiver<bytes::Bytes>,
    pl: &mut UnboundedReceiver<bytes::Bytes>,
    spot: (i32, i32),
) {
    assert_eq!(texts(&drain(gm)), [format!("You have recalled P{PL}")]);
    assert!(texts(&drain(pl)).contains(&"Admin is teleporting you.".to_string()));
    assert_eq!(pos(world, PL), spot);
}

/// `//line` is refused while the GM's target is themselves.
#[track_caller]
fn assert_refused_on_yourself(
    world: &mut World,
    gm: &mut UnboundedReceiver<bytes::Bytes>,
    line: &str,
) {
    aim(world, GM);
    drain(gm);
    gm_cmd(world, line);
    let refusal = sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF;
    assert!(has_system_message(&drain(gm), refusal), "//{line}");
}

// --- AdminTeleport -------------------------------------------------------------

/// `//teleport` reads floats and truncates; anything else is "Wrong
/// coordinates!".
#[test]
fn teleport_reads_floats() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "teleport 100.7 200.2 300");
    let (x, y, _) = at(&world, GM);
    assert_eq!((x, y), (100, 200));
    drain(&mut gm);
    gm_cmd(&mut world, "teleport 100 north 0");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Wrong coordinates!".to_string()]
    );
}

/// `//recall`: bare is silent, two names the usage line; a jailed player
/// stays; a recall tells both sides.
#[test]
fn recall_messages_and_jail() {
    let (mut world, _db, mut gm, mut pl) = gm_and_far_player();
    gm_cmd(&mut world, "recall");
    assert!(drain(&mut gm).is_empty(), "bare: nothing");
    gm_cmd(&mut world, "recall A B");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //recall <playername>".to_string()]
    );

    world.player_mut(PL).jailed = true;
    gm_cmd(&mut world, &format!("recall P{PL}"));
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![format!("Sorry, player P{PL} is in Jail.")]
    );
    assert_eq!(at(&world, PL).0, 5000, "stays in jail");

    world.player_mut(PL).jailed = false;
    drain(&mut pl);
    gm_cmd(&mut world, &format!("recall P{PL}"));
    assert_recalled(&world, &mut gm, &mut pl, (1000, 1000));
}

/// An offline name is Java's `changeCharacterPosition`: a DB update, then
/// one of its two lines.
#[test]
fn recall_of_an_offline_character_moves_the_stored_position() {
    let (mut world, mut db_rx, mut gm, _pl) = gm_and_far_player();
    drain_db(&mut db_rx);
    gm_cmd(&mut world, "recall Sleeper");
    let sent = drain_db(&mut db_rx).into_iter().any(|c| {
        matches!(c, db::DbCommand::MoveOfflineCharacter { ref char_name, x: 1000, y: 1000, z: 0, .. } if char_name == "Sleeper")
    });
    assert!(sent, "the DB is asked to move the row");

    handle_db_event(
        &mut world,
        db::DbEvent::OfflineCharacterMoved {
            client_id: 1,
            char_name: "Sleeper".into(),
            x: 1000,
            y: 1000,
            z: 0,
            moved: true,
        },
    );
    handle_db_event(
        &mut world,
        db::DbEvent::OfflineCharacterMoved {
            client_id: 1,
            char_name: "Ghost".into(),
            x: 1,
            y: 2,
            z: 3,
            moved: false,
        },
    );
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Player's [Sleeper] position is now set to (1000,1000,0).".to_string(),
            "Character not found or position unaltered.".to_string(),
        ]
    );
}

/// `//teleport_to_character` (Java `teleportToCharacter`): no player targeted
/// is `INVALID_TARGET`, yourself `YOU_CANNOT_USE_THIS_ON_YOURSELF`, a player
/// the jump and its line.
#[test]
fn teleport_to_character_guards_and_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "teleport_to_character");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
    assert_refused_on_yourself(&mut world, &mut gm, "teleport_to_character");
    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "teleport_to_character");
    assert!(texts(&drain(&mut gm)).contains(&format!("You have teleported to character P{PL}.")));
    assert_eq!(pos(&world, GM), (5000, 5000));
}

/// `//go*` with an offset that does not parse is the usage line, not a 150
/// nudge.
#[test]
fn go_bad_offset_is_the_usage_line() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    assert_eq!(
        gm_answer(&mut world, &mut gm, "gonorth far"),
        ["Usage: //go<north|south|east|west|up|down> [offset] (default 150)"]
    );
    assert_eq!(at(&world, GM).1, 1000, "nobody moved");
}

/// `//sendhome`: two names is the usage line; a name not online is
/// `THAT_PLAYER_IS_NOT_ONLINE`.
#[test]
fn sendhome_usage_and_offline() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd_confirmed(&mut world, "sendhome A B");
    assert!(texts(&drain(&mut gm)).contains(&"Usage: //sendhome <playername>".to_string()));
    gm_cmd_confirmed(&mut world, "sendhome Nobody");
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::THAT_PLAYER_IS_NOT_ONLINE
    ));
}

/// `//teleport_character`: no coordinates is Java's line; the GM themself is
/// refused; a player goes, with `//recall`'s lines (Java's null GM made this
/// throw — J, fixed).
#[test]
fn teleport_character_moves_the_targeted_player() {
    let (mut world, _db, mut gm, mut pl) = gm_and_far_player();
    gm_cmd(&mut world, "teleport_character");
    let lines = texts(&drain(&mut gm));
    assert_eq!(lines[0], "Wrong or no Coordinates given.");

    assert_refused_on_yourself(&mut world, &mut gm, "teleport_character 1 2 3");

    aim(&mut world, PL);
    drain(&mut gm);
    drain(&mut pl);
    gm_cmd(&mut world, "teleport_character 700 800 0");
    assert_recalled(&world, &mut gm, &mut pl, (700, 800));
}

// --- AdminDoorControl / AdminGeodata / AdminDebug -----------------------------

/// `//open <id>` answers nothing, even for an id that does not parse; only a
/// missing door target is "Incorrect target.".
#[test]
fn door_commands_are_silent() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "open abc");
    gm_cmd(&mut world, "openall");
    gm_cmd(&mut world, "closeall");
    commons::assert_empty!(texts(&drain(&mut gm)));
    gm_cmd(&mut world, "open");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Incorrect target.".to_string()]
    );
}

/// `//geo_can_move` has its own lines; `//geo_can_see` answers "Can see
/// target.", or the client's own `CANNOT_SEE_TARGET` across a wall.
#[test]
fn geo_can_move_and_see_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    install_wall_region(&mut world);
    aim(&mut world, PL);
    set_position(&mut world, GM, (100, 100, 0));
    set_position(&mut world, PL, (100, 300, 0));
    drain(&mut gm);
    for (line, answer) in [
        ("geo_can_move", "Can move beeline."),
        ("geo_can_see", "Can see target."),
    ] {
        assert_eq!(gm_answer(&mut world, &mut gm, line), [answer], "//{line}");
    }

    // The wall stands at x 160..176.
    set_position(&mut world, PL, (300, 100, 0));
    drain(&mut gm);
    assert_eq!(
        gm_answer(&mut world, &mut gm, "geo_can_move"),
        ["Can not move beeline!"]
    );
    gm_cmd(&mut world, "geo_can_see");
    let out = drain(&mut gm);
    commons::assert_empty!(texts(&out));
    assert!(has_system_message(&out, sm_ids::CANNOT_SEE_TARGET));
}

/// `//debug` lower-cases its line and reads a value as "on" or off.
#[test]
fn debug_value_is_on_or_off() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "debug DOORS ON");
    assert!(
        crate::game_loop::admin::debug_draw::flags(&world, GM).0,
        "ON is on"
    );
    drain(&mut gm);
    gm_cmd(&mut world, "debug doors maybe");
    assert!(
        !crate::game_loop::admin::debug_draw::flags(&world, GM).0,
        "anything else is off"
    );
}

/// Movement debugging refuses to start while the GM is walking.
#[test]
fn movement_debug_refuses_while_moving() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    {
        let speeds = world.comp_mut::<data::model::components::stats::Speeds>(GM);
        speeds.run_spd = 100.0;
        speeds.running = true;
    }
    gm_cmd(&mut world, "walk 1500 1000 0");
    assert!(
        world
            .objects
            .has_component::<data::model::components::space::Movement>(&GM)
    );
    drain(&mut gm);
    gm_cmd(&mut world, "debug movement on");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Cannot start debugging while moving.".to_string()]
    );
    assert!(!crate::game_loop::admin::debug_draw::flags(&world, GM).2);
}

// --- AdminZone / AdminShop -----------------------------------------------------

/// `//zone_check` serves `zone.htm` and then the region lines; the port-only
/// `//zones` alias is gone.
#[test]
fn zone_check_serves_the_page_and_region_lines() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "zone_check");
    let pkts = drain(&mut gm);
    assert!(has_opcode(&pkts, NPC_HTML_MESSAGE), "zone.htm");
    let lines = texts(&pkts);
    assert!(lines[0].starts_with("MapRegion: x:20 y:18"), "{lines:?}");
    assert_eq!(lines[1], "GeoRegion: 20_18");
    assert_eq!(lines[2], "Closest Town: Aden Castle Town");

    gm_cmd(&mut world, "zones");
    let pkts = drain(&mut gm);
    assert!(!has_opcode(&pkts, NPC_HTML_MESSAGE), "no alias");
    assert_eq!(
        texts(&pkts),
        vec!["Admin command 'zones' is not implemented yet.".to_string()]
    );
}

/// `//buy` with no such list is a bare `ActionFailed`; `//multisell` without
/// an id is Java's line.
#[test]
fn buy_and_multisell_failures() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "buy 999999");
    let pkts = drain(&mut gm);
    commons::assert_empty!(texts(&pkts));
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    gm_cmd(&mut world, "multisell");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Please specify multisell list ID.".to_string()]
    );
}

// --- AdminInstance / AdminInstanceZone -----------------------------------------

/// A bad template id is "Wrong parameters! Please try again."; teleport and
/// destroy of an unknown instance answer nothing.
#[test]
fn instance_commands_follow_java() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    assert_eq!(
        gm_answer(&mut world, &mut gm, "instancecreate abc"),
        ["Wrong parameters! Please try again."]
    );
    gm_cmd(&mut world, "instanceteleport 999");
    gm_cmd(&mut world, "instanceteleport");
    gm_cmd_confirmed(&mut world, "instancedestroy 999");
    commons::assert_empty!(texts(&drain(&mut gm)));
}

/// `//instancezone` with a non-player target shows nothing; the clear's
/// failures carry Java's exception text. J, fixed: an offline name says so,
/// not the NPE's message.
#[test]
fn instancezone_target_and_clear_failures() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    let npc = NPC_OID + 471;
    add_test_npc(&mut world, npc, 90514, "Monster", 1, 1000, 1000, 0);
    aim(&mut world, npc);
    drain(&mut gm);
    gm_cmd(&mut world, "instancezone");
    assert!(drain(&mut gm).is_empty(), "an NPC target: nothing");

    for (args, why) in [
        (String::new(), "null"),
        (format!(" P{PL} x"), "For input string: \"x\""),
        (" Nobody 1".to_string(), "The player Nobody is not online"),
    ] {
        gm_cmd(&mut world, &format!("instancezone_clear{args}"));
        assert_eq!(
            texts(&drain(&mut gm)),
            vec![
                format!("Failed clearing instance time: {why}"),
                "Usage: //instancezone_clear <playername> [instanceId]".to_string(),
            ],
            "'{args}'"
        );
    }
}

// --- AdminPForge ---------------------------------------------------------------

/// Bare `//forge_values` / `//forge_send` miss Java's arms; a value that does
/// not parse is the usage line without "Not enough values!".
#[test]
fn pforge_bare_forms_and_bad_values() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    gm_cmd(&mut world, "forge_values");
    gm_cmd(&mut world, "forge_send");
    commons::assert_empty!(drain(&mut gm));
    gm_cmd(&mut world, "forge_send sc 0x2F d nope");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec![
            "Usage: //forge_send sc|sb|cs opcode1[;opcode2[;opcode3]][ format value1 ... valueN] "
                .to_string()
        ]
    );
}

/// `//zone_check`'s castle line is the GM's clan's castle residence point.
#[test]
fn zone_check_names_the_castle_point() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.cfg.character.random_respawn_in_town = false;
    world.data.residence_restart_points =
        data::castle_zone_data::load_residence_restart_points(data::DIST_GAME).into();
    let mut clan = test_clan(700, GM);
    clan.castle_id = 1;
    world.clans.insert(700, clan);
    world.player_mut(GM).clan_id = 700;
    drain(&mut gm);
    gm_cmd(&mut world, "zone_check");
    let (x, y, z) = world.data.residence_restart_points[&1]
        .pick(false, 0)
        .unwrap();
    assert!(
        texts(&drain(&mut gm)).contains(&format!("TeleToLocation (Castle): x:{x} y:{y} z:{z}")),
        "the castle's point"
    );
}

// --- AdminOnline / AdminReload / AdminQuest ------------------------------------

/// `World.MAX_CONNECTED_COUNT` is a sampled peak, not the current count.
#[test]
fn online_reports_the_sampled_peak() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    crate::game_loop::admin::gm_util::sample_max_connected(&mut world);
    assert_eq!(world.max_connected, 2);
    world.max_connected = 7;
    crate::game_loop::admin::gm_util::sample_max_connected(&mut world);
    assert_eq!(
        world.max_connected, 7,
        "a lower count never lowers the peak"
    );
    gm_cmd(&mut world, "online");
    let out = texts(&drain(&mut gm));
    assert!(out.iter().any(|t| t == "Max connected: 7"), "{out:?}");
}

/// `ItemData.reload` leaves `EnchantItemOptionsData` alone: the tables
/// survive `//reload item`.
#[test]
fn reload_item_keeps_the_enchant_options() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    world.data = dist::game_data_owned();
    let (item_id, table) = world
        .data
        .item_data
        .all()
        .find(|t| !t.enchant_options.is_empty())
        .map(|t| (t.item_id, t.enchant_options.clone()))
        .expect("the dist has enchant options");
    gm_cmd_confirmed(&mut world, "reload item");
    assert_eq!(
        world.data.item_data.get(item_id).unwrap().enchant_options,
        table
    );
}

/// `//quest_info` lists the script's live `startQuestTimer` timers.
#[test]
fn quest_info_lists_the_timers() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let quest = world
        .quests
        .clone()
        .by_name("Q00903_TheCallOfAntharas")
        .expect("the quest")
        .name();
    crate::game_loop::quests::timers::start_quest_timer(
        &mut world, quest, "CHECK", 60_000, 0, GM, false,
    );
    gm_cmd(&mut world, &format!("quest_info {quest}"));
    let page = drain(&mut gm)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the page");
    assert!(
        page.contains("Timers:</font> <font color=00FF00></font>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "CHECK:</font> <font color=00FF00>Active: true Repeatable: false Player: Player:P{GM}[{GM}] Npc: null"
        )),
        "{page}"
    );
}

/// An id `World.findObject` cannot find is Java's NPE, nothing said. J,
/// fixed: it is answered as an ownerless item.
#[test]
fn delete_item_of_an_unknown_id_has_no_owner() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    assert_eq!(
        gm_answer(&mut world, &mut gm, "delete_item 987654"),
        ["Item doesn't have owner."]
    );
}

/// Coordinates off the map get each command's usual answer to bad ones, and
/// nobody moves.
#[test]
fn teleports_off_the_map_are_refused() {
    let (mut world, _db, mut gm, _pl) = gm_and_far_player();
    aim(&mut world, PL);
    let go = "Usage: //go<north|south|east|west|up|down> [offset] (default 150)";
    for (line, answer) in [
        ("teleport 1e12 0 0", vec!["Wrong coordinates!"]),
        ("teleport 0 0 2000000000", vec!["Wrong coordinates!"]),
        (
            "move_to 2147483647 0 0",
            vec!["Usage: //move_to <x> <y> <z>"],
        ),
        ("goeast 2147483647", vec![go]),
        ("teleport_character 0 -2147483648 0", vec![]),
        ("walk 2147483647 0 0", vec![]),
    ] {
        drain(&mut gm);
        assert_eq!(gm_answer(&mut world, &mut gm, line), answer, "//{line}");
        assert_eq!(pos(&world, GM), (1000, 1000), "//{line}");
        assert_eq!(pos(&world, PL), (5000, 5000), "//{line}");
    }
}
