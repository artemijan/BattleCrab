//! `RequestBypassToServer` and `RequestLinkHtml` against the html action
//! cache: validation, the origin's range, the non-html prefixes, the `npc_`
//! 2D radius, the handler target, and the handlers this batch added.
//!
//! These call the real handler, not the seeding wrapper in `mod.rs`.

use super::*;
use crate::game_loop::client::bypass::handle_request_bypass_to_server as bypass_handler;
use crate::game_loop::client::html_actions::{self, HtmlActionScope};
use crate::model::components::space::Position;
use crate::network::server_packets::opcodes;

const ME: i32 = 3101;
const FOLK: i32 = NPC_OID;

fn world_with_folk(npc_id: i32, x: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, FOLK, npc_id, "Folk", 5, x, 0, 0);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    drain(&mut rx);
    (world, rx)
}

/// An html window from `origin` holding `actions` as bypass buttons.
fn show_window(world: &World, origin: i32, actions: &[&str]) {
    let html: String = actions
        .iter()
        .map(|a| format!(r#"<a action="bypass -h {a}">x</a>"#))
        .collect();
    crate::game_loop::helpers::send_to_client(
        world,
        1,
        server_packets::npc_html_message(origin, &html),
    );
}

fn send(world: &mut World, command: &str) {
    bypass_handler(world, 1, &bypass_body(command));
}

fn has(pkts: &[Vec<u8>], opcode: u8) -> bool {
    pkts.iter().any(|p| p[0] == opcode)
}

fn has_ex(pkts: &[Vec<u8>], sub: i16) -> bool {
    pkts.iter()
        .any(|p| p.len() >= 3 && p[0] == opcodes::EX && i16::from_le_bytes([p[1], p[2]]) == sub)
}

/// A bypass no window sent is dropped without a reply; once a window holds
/// it, it routes (here `npc_<id>_Chat 0` → the dialog and the ActionFailed).
#[test]
fn only_a_bypass_a_window_sent_is_accepted() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    let chat = format!("npc_{FOLK}_Chat 0");
    send(&mut world, &chat);
    assert!(drain(&mut rx).is_empty(), "not cached");

    show_window(&world, FOLK, &[&chat]);
    drain(&mut rx);
    send(&mut world, &chat);
    let pkts = drain(&mut rx);
    assert!(has(&pkts, opcodes::NPC_HTML_MESSAGE));
    assert!(has(&pkts, opcodes::ACTION_FAIL));

    // A new window in the same scope replaces the old buttons.
    show_window(&world, FOLK, &["npc_1_Other"]);
    drain(&mut rx);
    send(&mut world, &chat);
    assert!(drain(&mut rx).is_empty(), "replaced");
}

/// The window's origin must be within 250 in 3D (inclusive). A window with
/// no origin is accepted anywhere.
#[test]
fn the_window_origin_must_be_in_range() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    let link = "Link default/x.htm";
    show_window(&world, FOLK, &[link]);
    world.objects.get_component_mut::<Position>(&ME).unwrap().z = 300;
    drain(&mut rx);
    send(&mut world, link);
    assert!(drain(&mut rx).is_empty(), "the origin is 316 away");

    world.objects.get_component_mut::<Position>(&ME).unwrap().z = 0;
    send(&mut world, link);
    assert!(has(&drain(&mut rx), opcodes::NPC_HTML_MESSAGE));

    show_window(&world, 0, &[link]);
    world.objects.get_component_mut::<Position>(&ME).unwrap().x = 5000;
    drain(&mut rx);
    send(&mut world, link);
    assert!(has(&drain(&mut rx), opcodes::NPC_HTML_MESSAGE), "no origin");
}

/// A `$` in a cached button matches any bypass that starts with the part
/// before it.
#[test]
fn a_dollar_button_matches_its_stem() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    show_window(&world, 0, &["Link default/$page"]);
    drain(&mut rx);
    send(&mut world, "Link default/x.htm");
    assert!(has(&drain(&mut rx), opcodes::NPC_HTML_MESSAGE));
    send(&mut world, "Link other/x.htm");
    assert!(drain(&mut rx).is_empty());
}

/// The non-html prefixes skip validation: `_bbshome` with the board off
/// answers "The community server is currently offline".
#[test]
fn a_board_bypass_needs_no_window() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    world.cfg.community_board.enabled = false;
    send(&mut world, "_bbshome");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THE_COMMUNITY_SERVER_IS_CURRENTLY_OFFLINE
    ));
}

/// `npc_` measures the NPC in 2D (strict). A village master 300 above but
/// 100 across answers its own `dissolve_clan` (the class override skips
/// `canInteract`); the shared `Chat` handler there does not, since
/// `Npc.onBypassFeedback` needs `canInteract`, which is 3D. 250 across is out
/// for both, and the ActionFailed always comes.
#[test]
fn an_npc_bypass_measures_in_2d() {
    let (mut world, ..) = test_world();
    add_test_npc(
        &mut world,
        FOLK,
        30026,
        "VillageMasterFighter",
        5,
        100,
        0,
        300,
    );
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let dissolve = format!("npc_{FOLK}_dissolve_clan");
    let chat = format!("npc_{FOLK}_Chat 0");
    show_window(&world, 0, &[&dissolve, &chat]);
    drain(&mut rx);

    send(&mut world, &dissolve);
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
    ));
    assert!(has(&pkts, opcodes::ACTION_FAIL));

    send(&mut world, &chat);
    let pkts = drain(&mut rx);
    assert!(!has(&pkts, opcodes::NPC_HTML_MESSAGE), "canInteract is 3D");
    assert!(has(&pkts, opcodes::ACTION_FAIL));

    world
        .objects
        .get_component_mut::<Position>(&FOLK)
        .unwrap()
        .x = 250;
    send(&mut world, &dissolve);
    let pkts = drain(&mut rx);
    assert!(!has(&pkts, opcodes::SYSTEM_MESSAGE), "2D 250 is out");
    assert!(has(&pkts, opcodes::ACTION_FAIL));
}

/// A bare handler gets the window's origin as its target: `pet_extract_window`
/// opens the window from an NPC's page and does nothing from a page with no
/// origin.
#[test]
fn a_bare_handler_targets_the_window_origin() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    show_window(&world, FOLK, &["pet_extract_window"]);
    drain(&mut rx);
    send(&mut world, "pet_extract_window");
    assert!(has_ex(&drain(&mut rx), opcodes::EX_SHOW_PET_EXTRACT_SYSTEM));

    show_window(&world, 0, &["pet_extract_window"]);
    drain(&mut rx);
    send(&mut world, "pet_extract_window");
    assert!(drain(&mut rx).is_empty());
}

/// `UpgradeEquipment` opens the upgrade window at Ferris (30847) only.
#[test]
fn only_ferris_opens_the_upgrade_window() {
    for (npc_id, opens) in [(30847, true), (39001, false)] {
        let (mut world, mut rx) = world_with_folk(npc_id, 100);
        let cmd = format!("npc_{FOLK}_UpgradeEquipment");
        show_window(&world, FOLK, &[&cmd]);
        drain(&mut rx);
        send(&mut world, &cmd);
        assert_eq!(
            has_ex(&drain(&mut rx), opcodes::EX_SHOW_UPGRADE_SYSTEM),
            opens,
            "npc {npc_id}"
        );
    }
}

/// `voice .online` runs the voiced command.
#[test]
fn the_voice_bypass_runs_a_voiced_command() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    world.cfg.custom_misc.online_command = true;
    show_window(&world, 0, &["voice .online"]);
    drain(&mut rx);
    send(&mut world, "voice .online");
    assert!(has(&drain(&mut rx), opcodes::SYSTEM_MESSAGE));
}

/// The `ServerBypass` flood protector is charged only after validation: a
/// dropped bypass leaves the budget alone.
#[test]
fn a_dropped_bypass_costs_no_flood_budget() {
    let (mut world, mut rx) = world_with_folk(39001, 100);
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorServerBypassInterval = 6000\n",
        ),
    );
    send(&mut world, "Link default/x.htm");
    show_window(&world, 0, &["Link default/x.htm"]);
    drain(&mut rx);
    send(&mut world, "Link default/x.htm");
    assert!(
        has(&drain(&mut rx), opcodes::NPC_HTML_MESSAGE),
        "first counted"
    );
    send(&mut world, "Link default/x.htm");
    assert!(drain(&mut rx).is_empty(), "second inside the window");
}

/// `disableValidation`: the hero diary records none of its buttons, and
/// `tutorial_close` clears the tutorial scope.
#[test]
fn unvalidated_windows_and_tutorial_close() {
    let (world, _rx) = world_with_folk(39001, 100);
    html_actions::send_unvalidated(
        &world,
        1,
        server_packets::npc_html_message(0, r#"<a action="bypass -h evil">x</a>"#),
    );
    assert_eq!(html_actions::validate(&world, 1, "evil"), -1);

    let mut world = world;
    crate::game_loop::helpers::send_to_client(
        &world,
        1,
        server_packets::tutorial_show_html(r#"<a action="bypass -h tutorial_close">x</a>"#),
    );
    html_actions::with_actions(&world, 1, |a| {
        a.add(HtmlActionScope::Tutorial, "tut_x".into())
    });
    assert_eq!(html_actions::validate(&world, 1, "tut_x"), 0);
    send(&mut world, "tutorial_close");
    assert_eq!(html_actions::validate(&world, 1, "tut_x"), -1);
}

/// The dye NPCs' `Script SymbolMaker Draw` button opens the dye list.
#[test]
fn the_symbol_maker_draw_button_opens_the_dye_list() {
    let (mut world, mut rx) = world_with_folk(31046, 100);
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(FOLK));
    show_window(&world, FOLK, &["Script SymbolMaker Draw"]);
    drain(&mut rx);
    send(&mut world, "Script SymbolMaker Draw");
    assert!(has(&drain(&mut rx), opcodes::HENNA_EQUIP_LIST));
}
