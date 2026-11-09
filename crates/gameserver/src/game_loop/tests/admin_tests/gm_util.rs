//! `AdminAdmin`, `AdminOnline`, `AdminTargetSay`, `AdminMessages`,
//! `AdminHtml`, `AdminDebug` and `AdminTest` against Java: the token and
//! `substring` quirks, the olympiad controls and the item-0 pages.

use super::*;
use crate::model::components::player::AdminFlags;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// A GM (client 1, `P7801`) and a player (client 2, `P7802`).
fn setup() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7801, 100);
    let mut user = ingame_player_access(&mut world, 2, 7802, 0);
    drain(&mut gm_rx);
    drain(&mut user);
    (world, gm_rx, user)
}

fn gm(world: &mut World, cmd: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
}

fn diet(world: &World) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&7801)
        .is_some_and(|f| f.diet)
}

/// The `NpcHtmlMessage` item id (the trailing int after the html).
fn html_item_id(pkts: &[Vec<u8>]) -> Option<i32> {
    let pkt = pkts
        .iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)?;
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_i32()?;
    r.read_string()?;
    r.read_i32()
}

/// `//diet off` runs out of tokens on Java's second `nextToken` and lands in
/// the toggling `catch`; `//diet x off` turns it off; `//diet x y` changes
/// nothing. The GM menu follows every time.
#[test]
fn diet_reads_a_second_token_for_off() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_diet on");
    assert!(diet(&world));
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Diet mode on."]);

    gm(&mut world, "admin_diet off");
    assert!(!diet(&world), "the catch toggled it off");
    gm(&mut world, "admin_diet off");
    assert!(diet(&world), "and back on");
    drain(&mut gm_rx);

    gm(&mut world, "admin_diet x off");
    assert!(!diet(&world));
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), vec!["Diet mode off."]);
    assert!(last_admin_html(&pkts).is_some(), "gm_menu shown");

    gm(&mut world, "admin_diet x y");
    assert!(!diet(&world));
    assert!(texts(&drain(&mut gm_rx)).is_empty());
}

/// `//tradeoff` cuts at 15: bare toggles, `on`/`off` set, a doubled space
/// changes nothing. The messages end in a full stop.
#[test]
fn tradeoff_cuts_at_fifteen() {
    let (mut world, mut gm_rx, _user) = setup();
    let refusal = |w: &World| {
        w.objects
            .get_component::<Player>(&7801)
            .unwrap()
            .trade_refusal
    };
    gm(&mut world, "admin_tradeoff");
    assert!(refusal(&world));
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Trade refusal enabled."]);
    gm(&mut world, "admin_tradeoff OFF");
    assert!(!refusal(&world));
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Trade refusal disabled."]);
    gm(&mut world, "admin_tradeoff  on");
    assert!(!refusal(&world));
    assert!(texts(&drain(&mut gm_rx)).is_empty());
}

/// `//gmlistoff` hides the GM from `/gmlist`, `//gmliston` shows them.
#[test]
fn gmlist_toggles_visibility() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_gmlistoff");
    assert!(
        world
            .objects
            .get_component::<Player>(&7801)
            .unwrap()
            .gm_hidden
    );
    gm(&mut world, "admin_gmliston");
    assert!(
        !world
            .objects
            .get_component::<Player>(&7801)
            .unwrap()
            .gm_hidden
    );
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Removed from GM list.", "Registered into GM list."]
    );
}

/// `//setconfig` stores a `float` and the panel prints it Java's way; a bad
/// value is the usage line, and the panel (item id 0) follows either way.
#[test]
fn setconfig_keeps_float_precision() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_setconfig RateXp 0.1");
    assert_eq!(world.cfg.rates.rate_xp, f64::from(0.1f32));
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), vec!["Config parameter RateXp set to 0.1"]);
    let html = last_admin_html(&pkts).unwrap();
    assert!(html.contains("Rate EXP</font> = 0.1<"), "{html}");
    assert_eq!(html_item_id(&pkts), Some(0));

    gm(&mut world, "admin_setconfig RateSp 2");
    assert!(
        last_admin_html(&drain(&mut gm_rx))
            .unwrap()
            .contains("Rate SP</font> = 2.0<")
    );

    gm(&mut world, "admin_setconfig RateSp abc");
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), vec!["Usage: //setconfig <parameter> <value>"]);
    assert!(last_admin_html(&pkts).is_some());

    // `config_server` is an exact `equals`.
    gm(&mut world, "admin_config_server x");
    assert!(drain(&mut gm_rx).is_empty());
}

/// `//olympiad_start` opens a full-length window on the next beat;
/// `//olympiad_stop` closes it and arms the next competition day. A second
/// start, or a stop with nothing running, is refused. Trailing text makes
/// either do nothing.
#[test]
fn olympiad_start_and_stop_now() {
    let (mut world, mut gm_rx, mut user) = setup();
    world.olympiad.period = 0;
    gm(&mut world, "admin_olympiad_start");
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), vec!["Olympiad competition started."]);
    assert!(last_admin_html(&pkts).unwrap().contains("Olympiad Info"));
    advance_ticks(&mut world, 1);
    assert!(world.olympiad.in_comp_period);
    let now = commons::util::now_millis();
    assert!(world.olympiad.comp_end_ms - now > world.cfg.olympiad.comp_period_ms - 5_000);
    assert!(
        drain(&mut user)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::THE_OLYMPIAD_HAS_BEGUN)
    );
    drain(&mut gm_rx);

    gm(&mut world, "admin_olympiad_start");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Olympiad competition cannot be started (already running, disabled or validation period)."
        ]
    );
    gm(&mut world, "admin_olympiad_stop now");
    assert!(drain(&mut gm_rx).is_empty(), "exact equals");
    assert!(world.olympiad.in_comp_period);

    gm(&mut world, "admin_olympiad_stop");
    assert!(!world.olympiad.in_comp_period);
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Olympiad competition ended. Games in progress will finish first."]
    );
    assert!(
        drain(&mut user)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::THE_OLYMPIAD_IS_OVER)
    );
    let tasks = world.scheduler.pending_tasks_for_test();
    assert!(!tasks.contains(&crate::scheduler::ScheduledTask::OlympiadCompEnd));
    assert!(tasks.contains(&crate::scheduler::ScheduledTask::OlympiadCompStart));
    assert!(world.olympiad.comp_start_ms > commons::util::now_millis());

    gm(&mut world, "admin_olympiad_stop");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Olympiad competition is not running."]
    );
}

/// `//olympiad_participants` needs two numbers of at least 2.
#[test]
fn olympiad_participants() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_olympiad_participants 1 5");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Minimum participants must be 2 or more."]
    );
    gm(&mut world, "admin_olympiad_participants 4");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //olympiad_participants <class based> <non class based>"]
    );
    gm(&mut world, "admin_olympiad_participants 4 6");
    let pkts = drain(&mut gm_rx);
    assert_eq!(
        texts(&pkts),
        vec!["Olympiad minimum participants set to 4 (class based) and 6 (non class based)."]
    );
    assert_eq!(world.cfg.olympiad.classed_participants, 4);
    assert_eq!(world.cfg.olympiad.nonclassed_participants, 6);
    let html = last_admin_html(&pkts).unwrap();
    assert!(html.contains("Class based:</td><td width=60><font color=\"LEVEL\">4<"));
    assert!(html.contains("Not running"));
    assert_eq!(html_item_id(&pkts), Some(0));
}

/// `//saveolymp`'s reply is lower-case in Java.
#[test]
fn saveolymp_message() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_saveolymp");
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["olympiad system saved."]);
}

/// `//settruehero` sends the GM nothing; `//givehero` asks the hero table,
/// so a `//sethero` toggle does not count as claimed.
#[test]
fn hero_commands() {
    use crate::model::components::combat::TargetRef;
    let (mut world, mut gm_rx, _user) = setup();
    world.objects.add_components(&7801, TargetRef(Some(7802)));
    gm(&mut world, "admin_settruehero");
    assert!(
        world
            .objects
            .get_component::<Player>(&7802)
            .unwrap()
            .true_hero
    );
    assert!(texts(&drain(&mut gm_rx)).is_empty());

    gm(&mut world, "admin_sethero");
    assert!(
        world
            .objects
            .get_component::<Player>(&7802)
            .unwrap()
            .is_hero
    );
    drain(&mut gm_rx);
    gm(&mut world, "admin_givehero");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["This player cannot claim the hero status."]
    );
}

/// `//online` prints Java's ten lines.
#[test]
fn online_report() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_online");
    let lines = texts(&drain(&mut gm_rx));
    assert_eq!(lines.len(), 10);
    assert_eq!(lines[0], "Online Player Report");
    assert_eq!(lines[1], "Total count: 2");
    assert_eq!(lines[2], "Total online: 2");
    assert_eq!(lines[3], "Total offline: 0");
    assert_eq!(lines[4], "Max connected: 0");
    assert_eq!(lines[8], "In instances: 0");
}

/// `//msg` needs its space; `//msgx` walks the quotes of the whole command
/// for each `str:` and reports a bad number with Java's exception text.
#[test]
fn msg_and_msgx() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_msg");
    assert!(drain(&mut gm_rx).is_empty());
    gm(&mut world, "admin_msg x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Command format: //msg <SYSTEM_MSG_ID>"]
    );

    gm(&mut world, "admin_msgx 1983 str:'two words' item:abc");
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts)[0], "Exception: For input string: \"abc\"");
    let sm = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == 1983)
        .expect("the message goes out");
    let mut r = commons::network::PacketReader::new(&sm[3..]);
    assert_eq!(r.read_u8(), Some(1), "one parameter");
    assert_eq!(r.read_u8(), Some(0), "text");
    assert_eq!(r.read_string().as_deref(), Some("two words"));

    gm(&mut world, "admin_msgx 1983");
    assert_eq!(texts(&drain(&mut gm_rx)).len(), 1, "usage");
}

/// `//loadhtml` reads a path under the datapack root; a missing one names
/// the path as typed.
#[test]
fn loadhtml_reads_from_the_root() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_loadhtml data/html/admin/gm_menu.htm");
    let html = last_admin_html(&drain(&mut gm_rx)).unwrap();
    assert!(!html.contains("My text is missing"));
    gm(&mut world, "admin_loadhtml nope.htm");
    assert_eq!(
        last_admin_html(&drain(&mut gm_rx)).unwrap(),
        "<html><body>My text is missing:<br>nope.htm</body></html>"
    );
    gm(&mut world, "admin_loadhtml");
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Usage: //loadhtml path"]);
}

/// `//debug`: any state word but `on` is off, the command is lower-cased,
/// and an unknown switch is the usage line.
#[test]
fn debug_switches() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_debug PACKETS ON");
    assert!(world.debug_packets);
    gm(&mut world, "admin_debug packets yes");
    assert!(!world.debug_packets, "anything but on is off");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Packet debugging on console is enabled.",
            "Packet debugging on console is disabled."
        ]
    );
    gm(&mut world, "admin_debug packets on menu");
    let pkts = drain(&mut gm_rx);
    assert_eq!(html_item_id(&pkts), Some(0), "the panel is a plain page");
    gm(&mut world, "admin_debug sound");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //debug <parameter> <value>"]
    );
    world.debug_packets = false;
}

/// `AdminPForge` on Java's control flow: the raw-command dispatch, late
/// decoding for `sc` (a bad operand sends nothing yet still shows the values
/// page), the substitutions' no-target answers, and `cs` always ending in the
/// usage.
#[test]
fn pforge_follows_java() {
    let (mut world, mut gm_rx, _user) = setup();
    let usage_send =
        "Usage: //forge_send sc|sb|cs opcode1[;opcode2[;opcode3]][ format value1 ... valueN] ";
    let usage_values = "Usage: //forge_values opcode1[ opcode2[ opcode3]] ;[ format]";

    // `equals("admin_forge")` / `startsWith("admin_forge_values ")`.
    gm(&mut world, "admin_forge x");
    gm(&mut world, "admin_forge_values");
    gm(&mut world, "admin_forge_send");
    assert!(drain(&mut gm_rx).is_empty());
    gm(&mut world, "admin_forge");
    assert!(has_admin_html(&drain(&mut gm_rx)));

    // Only the space: usage, no "Invalid op codes!".
    gm(&mut world, "admin_forge_values ");
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), vec![usage_values]);
    assert!(has_admin_html(&pkts));

    // A null format adds nothing to the bypass.
    gm(&mut world, "admin_forge_values 0x2F 1");
    let html = last_admin_html(&drain(&mut gm_rx)).unwrap();
    assert!(html.contains("0x2F;1\""), "{html}");
    gm(&mut world, "admin_forge_values 0x2F ; dd");
    let html = last_admin_html(&drain(&mut gm_rx)).unwrap();
    assert!(html.contains("0x2F dd $v0 $v1"), "{html}");

    // `sc` with no target: `$toid` and `$tx` are both 0.
    gm(&mut world, "admin_forge_send sc 0x2F dd $toid $tx");
    let pkts = drain(&mut gm_rx);
    assert!(pkts.contains(&vec![0x2F, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(has_admin_html(&pkts));
    assert!(texts(&pkts).is_empty());

    // An operand that will not decode: nothing sent, the page still shown.
    gm(&mut world, "admin_forge_send sc 0x2F d $tboid");
    let pkts = drain(&mut gm_rx);
    assert!(!pkts.iter().any(|p| p[0] == 0x2F));
    assert!(has_admin_html(&pkts));
    assert!(texts(&pkts).is_empty());

    gm(&mut world, "admin_forge_send sc 0x2F dd 1");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Not enough values!", usage_send]
    );

    // `cs` throws "Not implemented yet!" into the catch: usage alone…
    gm(&mut world, "admin_forge_send cs 0x2F d 1");
    assert_eq!(texts(&drain(&mut gm_rx)), vec![usage_send]);
    // …after the narrow `Byte.decode` of the opcode, before the operands.
    gm(&mut world, "admin_forge_send cs 200 d");
    assert_eq!(texts(&drain(&mut gm_rx)), vec![usage_send]);
    gm(&mut world, "admin_forge_send cs 0x2F d");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Not enough values!", usage_send]
    );
}

/// `AdminEvents`: `_menu` and the arm are tested on the whole line, and a
/// script that is not an `Event` fails the cast into each arm's usage —
/// the stop arm's naming `//event_start`, as Java's does.
#[test]
fn events_follow_java() {
    let (mut world, mut gm_rx, _user) = setup();
    let Some(quest) = world.quests.all().into_iter().find(|s| !s.is_event()) else {
        panic!("a non-event script is registered");
    };
    let q = quest.name().to_string();

    gm(&mut world, &format!("admin_event_start {q}"));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //event_start <eventname>"]
    );
    gm(&mut world, &format!("admin_event_stop {q}"));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //event_start <eventname>"]
    );
    gm(&mut world, &format!("admin_event_bypass {q} x"));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //event_bypass <eventname> <bypass>"]
    );
    // The menu arm never casts.
    gm(&mut world, &format!("admin_event_menu {q}"));
    let pkts = drain(&mut gm_rx);
    assert!(has_admin_html(&pkts));
    assert!(texts(&pkts).is_empty());

    // `contains("_menu")` on the whole line: the name carries it.
    gm(&mut world, "admin_event_stop Nothing_menu");
    let pkts = drain(&mut gm_rx);
    assert!(has_admin_html(&pkts));
    assert!(texts(&pkts).is_empty());
}

/// `AdminCamera`: the creature-target gate, the exact part counts, the
/// `//cam` range/duration swap and `//camex`'s zero duration.
#[test]
fn camera_follows_java() {
    let (mut world, mut gm_rx, _user) = setup();
    let ints = |pkt: &[u8]| -> Vec<i32> {
        pkt[1..]
            .chunks(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    };
    let camera =
        |rx: &mut UnboundedReceiver<bytes::Bytes>| drain(rx).into_iter().find(|p| p[0] == 0xD6);

    gm(&mut world, "admin_cam 1 2 3 4 5 6 7 8 9 10 11");
    assert_eq!(
        drain(&mut gm_rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
            .count(),
        1,
        "YOUR_TARGET_CANNOT_BE_FOUND"
    );
    world.objects.add_components(
        &7801,
        crate::model::components::combat::TargetRef(Some(7802)),
    );

    gm(&mut world, "admin_cam 1 2 3 4 5 6 7 8 9 10");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Usage: //cam force angle1 angle2 time range duration relYaw relPitch isWide relAngle"
        ]
    );
    gm(&mut world, "admin_cam 1 2 3 4 5 6 7 8 9 x 11");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_cam 1 2 3 4 5 6 7 8 9 x 11': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );
    // The twelfth part is required but never read.
    gm(&mut world, "admin_cam 1 2 3 4 5 6 7 8 9 10 junk");
    let pkt = camera(&mut gm_rx).expect("SpecialCamera");
    // range 5 goes out as the duration.
    assert_eq!(ints(&pkt), vec![7802, 1, 2, 3, 4, 5, 7, 8, 9, 10, 0]);

    gm(&mut world, "admin_camex 1 2 3 4 5 6 7 8 9");
    let pkt = camera(&mut gm_rx).expect("SpecialCamera");
    assert_eq!(ints(&pkt), vec![7802, 1, 2, 3, 4, 0, 6, 7, 8, 9, 0]);

    gm(&mut world, "admin_cam3 1 2 3 4 5 6 7 8 9 10 11");
    let pkt = camera(&mut gm_rx).expect("SpecialCamera");
    assert_eq!(ints(&pkt), vec![7802, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11]);
}

#[test]
fn fight_calculator_follows_java() {
    let (mut world, mut gm_rx, _user) = setup();
    for (id, lvl, name) in [
        (47101, 30, "Alpha"),
        (47102, 30, "Beta"),
        (47103, 31, "Gamma"),
    ] {
        let mut t = crate::data::npc_data::default_template(id);
        t.type_name = "Monster".into();
        t.level = lvl;
        t.name = name.into();
        world.data.npc_data.insert_for_test(t);
    }
    let html =
        |rx: &mut UnboundedReceiver<bytes::Bytes>| last_admin_html(&drain(rx)).unwrap_or_default();

    gm(&mut world, "admin_fight_calculator");
    assert!(html(&mut gm_rx).contains("<title>Select mobs to fight</title>"));
    // The tokenizer's misses are not caught.
    gm(&mut world, "admin_fight_calculator lvl1");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_fight_calculator lvl1': java.util.NoSuchElementException"
        ]
    );
    gm(&mut world, "admin_fight_calculator lvl1 x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_fight_calculator lvl1 x': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );
    // Every template of the level, whatever its type.
    gm(&mut world, "admin_fight_calculator lvl1 30 junk");
    let page = html(&mut gm_rx);
    assert!(page.contains("<title>Select first mob to fight</title>"));
    assert!(page.contains("admin_fight_calculator lvl1 30 lvl2 0 mid1 47101 mid2 0\">Alpha"));
    assert!(page.contains(">Beta<"));
    assert!(!page.contains("Gamma"));
    gm(
        &mut world,
        "admin_fight_calculator lvl1 30 lvl2 31 mid1 47101",
    );
    assert!(html(&mut gm_rx).contains("mid1 47101 mid2 47103\">Gamma"));
    gm(
        &mut world,
        "admin_fight_calculator lvl1 30 lvl2 31 mid1 47101 mid2 47103",
    );
    assert!(html(&mut gm_rx).contains("bypass -h admin_fight_calculator_show 47101 47103"));

    let npc_count = |world: &mut World| {
        let mut n = 0;
        world
            .objects
            .for_each_mut::<&crate::model::npc::Npc>(|_| n += 1);
        n
    };
    let before = npc_count(&mut world);
    gm(&mut world, "admin_fcs 47101 99999");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_fcs 47101 99999': java.lang.NullPointerException: Template is null!"
        ]
    );
    gm(&mut world, "admin_fcs 47101");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Exception during execution of  'admin_fcs 47101': java.util.NoSuchElementException"]
    );
    gm(&mut world, "admin_fight_calculator_show 47101 47102");
    let page = html(&mut gm_rx);
    assert!(
        page.contains("<td width=70>Alpha</td><td width=70>Beta</td>"),
        "{page}"
    );
    assert!(page.contains("<tr><td>made hits</td>"));
    assert!(page.contains("bypass -h admin_fight_calculator_show 47101 47102\""));
    // The sparring pair never entered the world and is gone again.
    assert_eq!(npc_count(&mut world), before);

    // Without ids it is the GM against their target.
    gm(&mut world, "admin_fcs");
    assert_eq!(
        drain(&mut gm_rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
            .count(),
        1,
        "INVALID_TARGET"
    );
    world.objects.add_components(
        &7801,
        crate::model::components::combat::TargetRef(Some(7802)),
    );
    gm(&mut world, "admin_fcs");
    let page = html(&mut gm_rx);
    assert!(
        page.contains("<td width=70>me</td><td width=70>target</td>"),
        "{page}"
    );
    assert!(page.contains("action=\"bypass -h admin_fight_calculator_show\""));
}

#[test]
fn goto_and_help_follow_java() {
    use crate::model::components::space::Position;
    let (mut world, mut gm_rx, _user) = setup();
    let pos = |world: &World, oid: i32| *world.objects.get_component::<Position>(&oid).unwrap();
    // A bare `//goto` keeps "admin_goto" and goes to `//list_positions`.
    gm(&mut world, "admin_goto  ");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //goto <area name, player name, npc name or npc id>"]
    );
    // Lowercased, spaces dropped; the second "jail" wins.
    gm(&mut world, "admin_goto Jail");
    let p = pos(&world, 7801);
    assert_eq!((p.x, p.y), (80151, -15445));
    assert!(texts(&drain(&mut gm_rx)).contains(&"You have been teleported.".to_string()));
    gm(&mut world, "admin_goto Giran Harbor");
    let p = pos(&world, 7801);
    assert_eq!((p.x, p.y), (47938, 186864));
    drain(&mut gm_rx);
    // A player, with the player's heading.
    if let Some(p) = world.objects.get_component_mut::<Position>(&7802) {
        (p.x, p.y, p.heading) = (1000, 2000, 777);
    }
    gm(&mut world, "admin_goto p7802");
    let p = pos(&world, 7801);
    assert_eq!((p.x, p.y, p.heading), (1000, 2000, 777));
    assert!(texts(&drain(&mut gm_rx)).contains(&"You have been teleported.".to_string()));
    // Naming yourself is the npc search.
    gm(&mut world, "admin_goto P7801");
    assert_eq!((pos(&world, 7801).x, pos(&world, 7801).y), (1000, 2000));
    assert!(!texts(&drain(&mut gm_rx)).contains(&"You have been teleported.".to_string()));

    let html =
        |rx: &mut UnboundedReceiver<bytes::Bytes>| last_admin_html(&drain(rx)).unwrap_or_default();
    gm(&mut world, "admin_help");
    assert!(html(&mut gm_rx).contains("<html"));
    gm(&mut world, "admin_help x");
    assert!(drain(&mut gm_rx).is_empty());
    // No `page`: page 1, the second five, in file order.
    gm(&mut world, "admin_commands");
    let page = html(&mut gm_rx);
    assert!(page.contains(
        "<tr><td height=40 width=400><font color=\"LEVEL\">//admin5</font></td><td height=40 width=400>Open mods panel.</td></tr>"
    ));
    assert!(
        page.contains("//gmlistoff<")
            && !page.contains("//admin4<")
            && !page.contains("//silence<")
    );
    assert!(page.contains("Page: 2/") && page.contains("bypass -h admin_commands page=0"));
    gm(&mut world, "admin_commands page=0");
    let page = html(&mut gm_rx);
    assert!(page.contains("//admin<") && page.contains("//admin4<") && !page.contains("//admin5<"));
    gm(&mut world, "admin_commands page=x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_commands page=x': java.lang.NumberFormatException: For input string: \"x\""
        ]
    );
    // Past the last page: the last one.
    gm(&mut world, "admin_commands page=9999");
    assert!(html(&mut gm_rx).contains("<font color=\"LEVEL\">//"));

    world.data.instance_templates =
        crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME);
    gm(&mut world, "admin_instancezones page=0");
    let page = html(&mut gm_rx);
    assert!(page.contains("<tr><td width=30 align=left>147</td><td width=200>Olympiad</td></tr>"));
    assert!(page.contains("<td width=30 align=left>184</td>") && !page.contains(">186<"));
    gm(&mut world, "admin_instancezones");
    assert!(html(&mut gm_rx).contains("<td width=30 align=left>186</td>"));
}

#[test]
fn olympiad_points_follow_java() {
    use crate::model::components::combat::TargetRef;
    let (mut world, mut gm_rx, _user) = setup();
    let points = |world: &World| world.olympiad.nobles.get(&7802).map(|n| n.points);
    gm(&mut world, "admin_addolypoints 5");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Usage: target a player and write the amount of points you would like to add.",
            "Example: //addolypoints 10",
            "However, keep in mind that you can't have less than 0 or more than 1000 points.",
        ]
    );
    let gm_oid = 7801;
    world.objects.add_components(&gm_oid, TargetRef(Some(7802)));
    gm(&mut world, "admin_addolypoints");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Exception during execution of  'admin_addolypoints': java.util.NoSuchElementException"
        ]
    );
    gm(&mut world, "admin_addolypoints -5");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Syntax: //addolypoints <points>"]
    );
    gm(&mut world, "admin_addolypoints 5");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["This player is not noblesse!"]
    );
    world
        .objects
        .get_component_mut::<Player>(&7802)
        .unwrap()
        .is_noble = true;
    // Removing needs a record; adding makes one (start points + the value).
    gm(&mut world, "admin_removeolypoints 5");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["This player hasn't played on Olympiad yet!"]
    );
    let start = world.cfg.olympiad.start_points;
    // `Integer.decode`: "010" is octal 8.
    gm(&mut world, "admin_addolypoints 010");
    assert_eq!(points(&world), Some(start + 8));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![format!(
            "Player P7802 now has {} Olympiad points.",
            start + 8
        )]
    );
    gm(&mut world, "admin_addolypoints 2000");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["You can't set more than 1000 or less than 0 Olympiad points!"]
    );
    gm(&mut world, "admin_removeolypoints 9999");
    assert_eq!(points(&world), Some(0));
    drain(&mut gm_rx);
    // `//setolypoints` subtracts and never refuses.
    gm(&mut world, "admin_setolypoints 30");
    assert_eq!(points(&world), Some(-30));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Player P7802 now has -30 Olympiad points."]
    );

    // `//olympiad_game`: the checks print `Player.toString()`.
    gm(&mut world, "admin_olympiad_game");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Syntax: //olympiad_game <player name>"]
    );
    gm(&mut world, "admin_olympiad_game nobody");
    assert!(has_sm(&drain(&mut gm_rx), 50));
    gm(&mut world, "admin_olympiad_game p7801");
    assert!(has_sm(&drain(&mut gm_rx), 51));
    gm(&mut world, "admin_olympiad_game P7802");
    let out = texts(&drain(&mut gm_rx));
    assert_eq!(out.len(), 1);
    assert!(out[0].starts_with("Player Player:P7802[7802] "), "{out:?}");
    assert!(world.olympiad.stadiums.iter().all(|s| s.game.is_none()));
}

#[test]
fn zone_builder_follows_java() {
    use crate::enums::AdminTeleportType;
    use crate::model::components::player::{ZoneBuildPoints, ZoneSavePending};
    let (mut world, mut gm_rx, _user) = setup();
    // A private root: the save writes `data/zones/<name>-<millis>.xml` there.
    let root = std::env::temp_dir().join(format!("zone_build_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data/html/admin")).unwrap();
    std::fs::copy(
        format!("{}data/html/admin/zone_builder.htm", crate::data::DIST_GAME),
        root.join("data/html/admin/zone_builder.htm"),
    )
    .unwrap();
    world.data.root = format!("{}/", root.display());
    let html =
        |rx: &mut UnboundedReceiver<bytes::Bytes>| last_admin_html(&drain(rx)).unwrap_or_default();
    let click = |world: &mut World, at: (i32, i32, i32)| {
        crate::game_loop::space::position::handle_move_to_location(
            world,
            1,
            &move_body(at, (0, 0, 0), 1),
        );
    };
    let points = |world: &World| {
        world
            .objects
            .get_component::<ZoneBuildPoints>(&7801)
            .map(|z| z.0.clone())
    };

    gm(&mut world, "admin_zone_build");
    assert!(html(&mut gm_rx).contains("value=\"Enable Draw\""));
    gm(&mut world, "admin_zone_build x");
    assert!(drain(&mut gm_rx).is_empty());
    gm(&mut world, "admin_zone_build_toggle");
    let out = drain(&mut gm_rx);
    assert_eq!(
        texts(&out),
        vec!["Draw zone active. Click on point to record."]
    );
    assert!(
        last_admin_html(&out)
            .unwrap()
            .contains("value=\"Disable Draw\"")
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&7801)
            .unwrap()
            .tele_mode,
        AdminTeleportType::ZonePoint
    );
    // A click is a point, not a walk.
    click(&mut world, (100, 200, -300));
    let out = drain(&mut gm_rx);
    assert!(
        texts(&out)
            .contains(&"Point saved [Location] X: 100 Y: 200 Z: -300 Heading: 0".to_string())
    );
    assert!(
        last_admin_html(&out)
            .unwrap()
            .contains("<tr><td width=20>0</td><td width=120>X: 100 Y: 200 Z: -300</td>")
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert!(!world.objects.has_component::<Movement>(&7801));
    click(&mut world, (110, 210, -300));
    click(&mut world, (120, 220, -300));
    drain(&mut gm_rx);
    assert_eq!(points(&world).unwrap().len(), 3);
    // Delete: a bad index does nothing; down to one point clears all.
    gm(&mut world, "admin_zone_build_delete x");
    gm(&mut world, "admin_zone_build_delete 7");
    assert_eq!(points(&world).unwrap().len(), 3);
    gm(&mut world, "admin_zone_build_delete 1");
    assert_eq!(
        points(&world).unwrap(),
        vec![(100, 200, -300), (120, 220, -300)]
    );
    gm(&mut world, "admin_zone_build_delete 0");
    assert_eq!(points(&world), None);
    drain(&mut gm_rx);

    // Save: "no" drops the action; "yes" writes the file and clears.
    click(&mut world, (100, 200, -300));
    click(&mut world, (110, 210, -300));
    gm(&mut world, "admin_zone_build_save");
    assert!(world.objects.has_component::<ZoneSavePending>(&7801));
    let dlg = |world: &mut World, answer: i32| {
        crate::game_loop::client::dispatch::on_packet(
            world,
            1,
            [
                vec![cop::DLG_ANSWER],
                dlg_answer_body(server_packets::S1_3_MESSAGE_ID, answer, 0),
            ]
            .concat(),
        );
    };
    dlg(&mut world, 0);
    assert!(!world.objects.has_component::<ZoneSavePending>(&7801));
    assert_eq!(points(&world).unwrap().len(), 2);
    drain(&mut gm_rx);
    // No `data/zones` yet: Java's `FileNotFoundException` message.
    gm(&mut world, "admin_zone_build_save");
    dlg(&mut world, 1);
    let out = texts(&drain(&mut gm_rx));
    assert!(
        out.iter()
            .any(|t| t.starts_with("Failed to save zone: data/zones/P7801-")
                && t.ends_with(".xml (No such file or directory)")),
        "{out:?}"
    );
    std::fs::create_dir_all(root.join("data/zones")).unwrap();
    gm(&mut world, "admin_zone_build_save");
    dlg(&mut world, 1);
    let out = texts(&drain(&mut gm_rx));
    assert!(
        out.iter()
            .any(|t| t.starts_with("Zone saved at data/zones/P7801-")),
        "{out:?}"
    );
    assert_eq!(points(&world), None);
    let file = std::fs::read_dir(root.join("data/zones"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let xml = std::fs::read_to_string(file).unwrap();
    assert!(xml.contains("type=\"ScriptZone\" shape=\"NPoly\" minZ=\"-1300\" maxZ=\"700\">"));
    assert!(xml.contains("\t\t<node X=\"100\" Y=\"200\" />\n\t\t<node X=\"110\" Y=\"210\" />\n"));
    // Nothing recorded: the message, no file.
    gm(&mut world, "admin_zone_build_save");
    dlg(&mut world, 1);
    assert!(texts(&drain(&mut gm_rx)).contains(&"No path entries to save.".to_string()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn regions_follow_java() {
    use crate::model::components::space::Position;
    use crate::world as w;
    // The grid: 288 × 272 cells, 16 layers; exactly 16000 is past the array.
    assert_eq!(
        (
            w::OFFSET_X,
            w::OFFSET_Y,
            w::REGIONS_X,
            w::REGIONS_Y,
            w::REGIONS_Z
        ),
        (144, 128, 288, 272, 16)
    );
    assert_eq!(
        (
            w::region_z(-20000),
            w::region_z(-16000),
            w::region_z(15999),
            w::region_z(16000),
            w::region_z(16001)
        ),
        (0, 0, 15, 16, 15)
    );
    assert_eq!(w::world_region(1000, 2000, -3000), Some((144, 128, 6)));
    assert_eq!(w::world_region(1000, 2000, 16000), None);
    assert_eq!(w::surrounding_regions((0, 0, 0)).len(), 8);
    assert!(
        w::surrounding_regions((w::REGIONS_X, 5, 5))
            .iter()
            .all(|r| r.0 < w::REGIONS_X)
    );
    assert_eq!(w::surrounding_regions((10, 10, 5))[0], (9, 9, 4));

    let (mut world, mut gm_rx, _user) = setup();
    if let Some(p) = world.objects.get_component_mut::<Position>(&7801) {
        (p.x, p.y, p.z) = (1000, 2000, -3000);
    }
    let int_at = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    gm(&mut world, "admin_showregions");
    let out = drain(&mut gm_rx);
    let pkt = out
        .iter()
        .find(|p| p.len() > 47 && p[0] == server_packets::opcodes::EX)
        .unwrap();
    // 27 boxes of 12 lines; the first box (143, 127, 5) is green.
    assert_eq!(int_at(pkt, 47), 27 * 12);
    assert_eq!(
        (int_at(pkt, 54), int_at(pkt, 58), int_at(pkt, 62)),
        (0, 255, 0)
    );
    assert_eq!(
        (int_at(pkt, 70), int_at(pkt, 74), int_at(pkt, 78)),
        (-2048, -2048, -6000)
    );
    assert_eq!(
        *pkt,
        server_packets::ex_server_primitive("DebugRegion", 1000, 2000, -16000, &{
            let mut lines = Vec::new();
            for r in w::surrounding_regions((144, 128, 6)) {
                let (x0, y0, z0) = ((r.0 - 144) << 11, (r.1 - 128) << 11, -16000 + r.2 * 2000);
                let (x1, y1, z1) = (x0 + 2048, y0 + 2048, z0 + 2000);
                let c = if r == (144, 128, 6) {
                    0xFFC800
                } else {
                    0x00FF00
                };
                for z in [z0, z1] {
                    lines.push((c, (x0, y0, z), (x1, y0, z)));
                    lines.push((c, (x1, y0, z), (x1, y1, z)));
                    lines.push((c, (x1, y1, z), (x0, y1, z)));
                    lines.push((c, (x0, y1, z), (x0, y0, z)));
                }
                for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                    lines.push((c, (x, y, z0), (x, y, z1)));
                }
            }
            lines
        })
    );
    // `clear` anywhere in the command erases.
    gm(&mut world, "admin_region clear");
    let out = drain(&mut gm_rx);
    assert_eq!(
        out,
        vec![server_packets::ex_server_primitive(
            "DebugRegion",
            1000,
            2000,
            -16000,
            &[(0, (1000, 2000, -16000), (1000, 2000, -16000))]
        )]
    );
    // Out of the grid: nothing.
    if let Some(p) = world.objects.get_component_mut::<Position>(&7801) {
        p.z = 16000;
    }
    gm(&mut world, "admin_region");
    assert!(drain(&mut gm_rx).is_empty());
}
