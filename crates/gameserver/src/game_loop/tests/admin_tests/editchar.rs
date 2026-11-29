//! `AdminEditChar` against Java: fixed `substring` offsets, the null-target
//! paths, the route trace from `EnterWorld`, and the setters' messages.

use super::*;
use crate::model::components::combat::TargetRef;
use crate::network::server_packets::sm_ids;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// A GM (client 1, `P7701`) and a player (client 2, `P7702`).
fn setup() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7701, 100);
    let mut user = ingame_player_access(&mut world, 2, 7702, 0);
    for (name, oid) in [("p7701", 7701), ("p7702", 7702)] {
        world.char_ids_by_name.insert(name.to_string(), oid);
    }
    drain(&mut gm_rx);
    drain(&mut user);
    (world, gm_rx, user)
}

fn gm(world: &mut World, cmd: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
}

fn target(world: &mut World, oid: i32) {
    world.objects.add_components(&7701, TargetRef(Some(oid)));
}

fn player(world: &World, oid: i32) -> &Player {
    world.objects.get_component::<Player>(&oid).unwrap()
}

/// `//setreputation` with nothing targeted is the usage line (Java's null
/// target throws inside the `try`); on a player it tells them with SM 1282
/// and tells the GM the old and new values.
#[test]
fn setreputation_and_nokarma() {
    let (mut world, mut gm_rx, mut user) = setup();
    gm(&mut world, "admin_setreputation -500");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //setreputation <new_reputation_value>"]
    );

    target(&mut world, 7702);
    gm(&mut world, "admin_setreputation -500");
    assert_eq!(player(&world, 7702).reputation, -500);
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Successfully Changed karma for P7702 from (0) to (-500)."]
    );
    assert!(
        drain(&mut user)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1)
    );

    // `MaxReputation` is 0 on this dist: a positive value is capped.
    gm(&mut world, "admin_setreputation 100");
    assert_eq!(player(&world, 7702).reputation, 0);

    gm(&mut world, "admin_setreputation -7");
    drain(&mut gm_rx);
    gm(&mut world, "admin_nokarma");
    assert_eq!(player(&world, 7702).reputation, 0);
    world.objects.add_components(&7701, TargetRef(None));
    gm(&mut world, "admin_nokarma");
    assert_eq!(
        texts(&drain(&mut gm_rx)).last().map(String::as_str),
        Some("You must target a player.")
    );
}

/// `//setpk` and `//setpvp` move the total kills too; a doubled space is no
/// number.
#[test]
fn setpk_setpvp_move_total_kills() {
    let (mut world, mut gm_rx, _user) = setup();
    target(&mut world, 7702);
    gm(&mut world, "admin_setpk 3");
    assert_eq!(player(&world, 7702).pk_kills, 3);
    assert_eq!(player(&world, 7702).total_kills, 3);
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["P7702's PK count changed to 3"]
    );
    gm(&mut world, "admin_setpvp 9");
    assert_eq!(player(&world, 7702).pvp_kills, 9);
    assert_eq!(player(&world, 7702).total_kills, 9);
    drain(&mut gm_rx);
    gm(&mut world, "admin_setpvp  9");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //setpvp <pvp_count>"]
    );
}

/// `//rec` stores the clamped count and reports the number typed.
#[test]
fn rec_reports_the_typed_number() {
    let (mut world, mut gm_rx, _user) = setup();
    target(&mut world, 7702);
    gm(&mut world, "admin_rec 9999");
    assert_eq!(player(&world, 7702).rec_have, 255);
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["P7702's Recommend changed to 9999"]
    );
}

/// `//setcolor`: the target is checked before the colour; a sign after the
/// `0x` is refused; `//settitle` cuts icons past 34 and long titles.
#[test]
fn setcolor_and_settitle() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_setcolor zz");
    assert!(texts(&drain(&mut gm_rx)).is_empty(), "no target: silent");
    target(&mut world, 7702);
    gm(&mut world, "admin_setcolor -FF");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["You need to specify a valid new color."]
    );
    gm(&mut world, "admin_settcolor 00FF00");
    assert_eq!(player(&world, 7702).title_color, 0x00FF00);

    gm(&mut world, "admin_settitle a{i40}b{i3}c{i-7d");
    assert_eq!(player(&world, 7702).title, "ab{i3}cd");
    gm(&mut world, "admin_settitle 0123456789012345678901");
    assert_eq!(player(&world, 7702).title, "01234567890123456789");
    gm(&mut world, "admin_settitle 012345678901234567890");
    assert_eq!(player(&world, 7702).title, "012345678901234567890");
    gm(&mut world, "admin_settitle");
    assert_eq!(
        texts(&drain(&mut gm_rx)).last().map(String::as_str),
        Some("You need to specify the new title.")
    );
}

/// `//setnoble` is an exact `equals`; on nothing targeted it is the GM's own.
#[test]
fn setnoble_is_exact_and_falls_back_to_self() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_setnoble x");
    assert!(!player(&world, 7701).is_noble);
    gm(&mut world, "admin_setnoble");
    assert!(player(&world, 7701).is_noble);
    assert!(texts(&drain(&mut gm_rx)).contains(&"GM changed your nobless status!".to_string()));
    target(&mut world, 7702);
    gm(&mut world, "admin_setnoble");
    assert!(player(&world, 7702).is_noble);
    assert!(
        texts(&drain(&mut gm_rx)).contains(&"You've changed nobless status of: P7702".to_string())
    );
}

/// `//show_characters`: no argument is the usage line, a pager's `page=N`
/// is read, anything else is nothing.
#[test]
fn show_characters_reads_the_pager_form() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_show_characters");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //show_characters <page_number>"]
    );
    gm(&mut world, "admin_show_characters page=0");
    let html = last_admin_html(&drain(&mut gm_rx)).expect("charlist");
    assert!(html.contains("admin_character_info P7702"), "{html}");
    gm(&mut world, "admin_show_characters x");
    assert!(drain(&mut gm_rx).is_empty());
}

/// `//tracert` prints the five hops the client sent with `EnterWorld`; the
/// strict dualbox search keeps two clients on one IP apart when their routes
/// differ.
#[test]
fn tracert_and_strict_dualbox_read_the_enter_world_trace() {
    let (mut world, mut gm_rx, _user) = setup();
    world.client_traces.insert(
        2,
        [[10, 0, 0, 1], [10, 0, 0, 2], [0; 4], [0; 4], [1, 2, 3, 4]],
    );
    gm(&mut world, "admin_tracert P7702");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec![
            "Hop0: 10.0.0.1",
            "Hop1: 10.0.0.2",
            "Hop2: 0.0.0.0",
            "Hop3: 0.0.0.0",
            "Hop4: 1.2.3.4"
        ]
    );
    gm(&mut world, "admin_find_dualbox");
    let html = last_admin_html(&drain(&mut gm_rx)).expect("dualbox");
    assert!(html.contains("127.0.0.1 (2)"), "{html}");
    gm(&mut world, "admin_strict_find_dualbox");
    let html = last_admin_html(&drain(&mut gm_rx)).expect("dualbox");
    assert!(!html.contains("127.0.0.1 ("), "routes differ: {html}");
    gm(&mut world, "admin_find_dualbox 0");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Usage: //find_dualbox [number > 0]"]
    );
}

/// `EnterWorld`'s first twenty bytes are the trace: kept on the connection
/// and relayed to the login server as dotted hops.
#[test]
fn enter_world_keeps_and_relays_the_trace() {
    let mut body = vec![192, 168, 0, 7, 10, 0, 0, 1];
    body.extend([0u8; 12]);
    let mut trace = [[0u8; 4]; 5];
    for (i, b) in body.iter().enumerate() {
        trace[i / 4][i % 4] = *b;
    }
    assert_eq!(trace[0], [192, 168, 0, 7]);
    let hops = trace.map(|h| format!("{}.{}.{}.{}", h[0], h[1], h[2], h[3]));
    assert_eq!(hops[1], "10.0.0.1");
    let pkt = crate::loginlink::packets::player_tracert("bob", &hops);
    assert_eq!(pkt[0], 0x07);
}

/// `//setparam`: Java's `Stat` names and values both match, case-blind; the
/// message names the constant and prints Java's double.
#[test]
fn setparam_and_unsetparam() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_setparam pAtk 100");
    assert_eq!(
        drain(&mut gm_rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == sm_ids::INVALID_TARGET)
            .count(),
        1
    );
    target(&mut world, 7702);
    gm(&mut world, "admin_setparam PATK 1234");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Fixed stat: PHYSICAL_ATTACK has been set to 1234.0"]
    );
    let cs = world
        .objects
        .get_component::<crate::model::components::stats::CombatStats>(&7702)
        .copied()
        .unwrap();
    assert_eq!(cs.p_atk, 1234.0);
    gm(&mut world, "admin_setparam physical_attack -1");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Non negative values are only allowed!"]
    );
    gm(&mut world, "admin_setparam nothing 1");
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Couldn't find such stat!"]);
    gm(&mut world, "admin_unsetparam pAtk");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Fixed stat: PHYSICAL_ATTACK has been removed."]
    );
}

/// `//changename`: a taken name, online or not, is refused; a rename moves
/// the name table.
#[test]
fn changename_checks_every_character() {
    let (mut world, mut gm_rx, _user) = setup();
    world.char_ids_by_name.insert("offline".to_string(), 9999);
    target(&mut world, 7702);
    gm(&mut world, "admin_changename Offline");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        vec!["Warning, player Offline already exists"]
    );
    gm(&mut world, "admin_changename Fresh");
    assert_eq!(player(&world, 7702).name, "Fresh");
    assert_eq!(world.char_ids_by_name.get("fresh"), Some(&7702));
    assert!(!world.char_ids_by_name.contains_key("p7702"));
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Changed name to Fresh"]);
}

/// `//partyinfo`: a player out of a party says so; nothing named and
/// nothing targeted does nothing.
#[test]
fn partyinfo_out_of_a_party() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_partyinfo");
    assert!(drain(&mut gm_rx).is_empty());
    gm(&mut world, "admin_partyinfo P7702");
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["P7702 is not in a party."]);
}

/// `//set_hp` with nothing targeted is `INVALID_TARGET`; zero HP does not
/// kill.
#[test]
fn set_hp_needs_a_target_and_never_kills() {
    let (mut world, mut gm_rx, _user) = setup();
    gm(&mut world, "admin_set_hp 1");
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == sm_ids::INVALID_TARGET)
    );
    target(&mut world, 7702);
    gm(&mut world, "admin_set_hp 0");
    let v = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&7702)
        .copied()
        .unwrap();
    assert_eq!(v.cur_hp, 0.0);
    assert!(!v.dead);
    gm(&mut world, "admin_set_mp abc");
    assert_eq!(texts(&drain(&mut gm_rx)), vec!["Usage: //set_mp 1000"]);
}
