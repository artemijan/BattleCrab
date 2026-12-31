//! NPC bypass verbs are case-insensitive: the datapack writes both `Multisell`
//! and `multisell`, and uses `Link` both bare and NPC-scoped.

use super::npc_tests::{assert_shows, window_after};
use super::*;

const DIST: &str = data::DIST_GAME;

const TRADER_ID: i32 = 99_097;
const TRADER_LIST: i32 = 990_971;
const FISHERMAN_ID: i32 = 30845;

const NPC_OID: i32 = 5101;
const PLAYER_OID: i32 = 3101;

fn npc_world(npc_id: i32) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, npc_id, "Merchant", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    (world, db_rx, rx)
}

/// The list id follows the opcode and the Helios byte.
fn multisell_list_id(pkt: &[u8]) -> i32 {
    i32::from_le_bytes(pkt[2..6].try_into().unwrap())
}

fn opened_list(pkts: &[Vec<u8>]) -> Option<i32> {
    pkts.iter()
        .find(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST)
        .map(|p| multisell_list_id(p))
}

#[test]
fn a_registered_handler_verb_routes_whatever_its_casing() {
    let (mut world, _db_rx, mut rx) = npc_world(TRADER_ID);
    let list = test_multisell(TRADER_LIST, TRADER_ID, &[(&[(41, 1)], (42, 1))]);
    world.data.multisells.insert_for_test(list);
    for spelling in ["multisell", "Multisell", "MULTISELL", "MuLtIsElL"] {
        bypass(
            &mut world,
            1,
            &format!("npc_{NPC_OID}_{spelling} {TRADER_LIST}"),
        );
        assert_eq!(
            opened_list(&drain(&mut rx)),
            Some(TRADER_LIST),
            "[{spelling}] is the same handler as `multisell`"
        );
    }
}

#[test]
fn an_npc_instance_verb_stays_case_sensitive() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_create_clan Myclan"));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::YOU_DO_NOT_MEET_THE_CRITERIA_IN_ORDER_TO_CREATE_A_CLAN
        ),
        "the exact spelling routes"
    );

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_Create_Clan Myclan"));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).is_empty(),
        "a re-cased instance verb is unhandled, like Java's startsWith"
    );
}

fn linked_page(page: &str) -> String {
    let (mut world, _db_rx, mut rx) = npc_world(FISHERMAN_ID);
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_Link {page}"));
    served_html(&mut rx).expect("a window is sent")
}

#[test]
fn an_npc_scoped_link_serves_the_whitelisted_page() {
    let html = linked_page("fisherman/fishing_manual002.htm");
    assert!(
        html.contains("Fishing Manual"),
        "served the requested page, got: {html}"
    );
    assert!(
        html.contains(&format!("npc_{NPC_OID}_Link")),
        "the page's %objectId% is substituted with the clicked NPC, got: {html}"
    );
}

#[test]
fn an_npc_scoped_link_refuses_a_page_outside_the_whitelist() {
    let html = linked_page("merchant/30097.htm");
    assert!(html.is_empty(), "off-whitelist page is not served: {html}");
}

fn help_answer(page: &str) -> Vec<Vec<u8>> {
    let (mut world, _db_rx, mut rx) = npc_world(FISHERMAN_ID);
    world.data.root = DIST.to_string();
    let command = format!("player_help {page}");
    seen_after(&mut world, &mut rx, |w| bypass(w, 1, &command))
}

#[test]
fn player_help_opens_a_help_page() {
    let html = html_among(&help_answer("7100.htm")).expect("the page opens");
    assert!(!html.is_empty(), "and carries the file's text");
}

/// A `#<itemId>` suffix makes the dialog item-bound: the client keeps it open
/// when a button inside is pressed, so the help book can page.
#[test]
fn player_help_marks_the_dialog_item_bound() {
    let pkts = help_answer("classchange/7096-2.htm#7096");
    let pkt = packet_of(&pkts, server_packets::opcodes::NPC_HTML_MESSAGE);
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let _object_id = r.read_i32().unwrap();
    let _html = r.read_string().unwrap();
    assert_eq!(
        r.read_i32().unwrap(),
        7096,
        "bound to the book that opened it"
    );
}

#[test]
fn player_help_refuses_a_traversal_path() {
    assert!(
        html_among(&help_answer("../../config/Server.ini")).is_none(),
        "nothing is served for a traversal attempt"
    );
}

fn by_a_fisherman() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, rx) = npc_world(FISHERMAN_ID);
    world.data.root = DIST.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST).into();
    (world, rx)
}

#[test]
fn territory_status_answers_for_an_unowned_castle() {
    let (mut world, mut rx) = by_a_fisherman();
    drain(&mut rx);

    let command = format!("npc_{NPC_OID}_TerritoryStatus");
    let html = window_after(&mut world, &mut rx, &command);
    assert!(
        html.contains("not currently under the rule of any clan"),
        "the no-clan page, got: {html}"
    );
    // A literal `%` is legitimate in the owned page ("Tax Rate : N %"), so only
    // the placeholders are checked.
    for token in ["%castlename%", "%territory%", "%objectId%"] {
        assert!(!html.contains(token), "{token} is still unfilled: {html}");
    }
}

#[test]
fn territory_status_names_the_lord_of_an_owned_castle() {
    let (mut world, mut rx) = by_a_fisherman();
    let castle_id = world.data.zone_data.nearest_castle_at(0, 0, 0).unwrap();
    world.castles = vec![castle_row(castle_id, "Giran")];
    let clan = Clan {
        name: "Holders".into(),
        castle_id,
        members: vec![model::clan::ClanMember {
            level: 80,
            power_grade: 1,
            ..clan_member(4242, "Lordy")
        }],
        ..test_clan(900, 4242)
    };
    world.clans.insert(900, clan);
    drain(&mut rx);

    let command = format!("npc_{NPC_OID}_TerritoryStatus");
    let html = window_after(&mut world, &mut rx, &command);
    assert_shows(
        &html,
        &[
            ("Lordy", "the lord is named"),
            ("Holders", "and their clan"),
            ("Giran", "and the castle"),
        ],
    );
    for token in [
        "%castlename%",
        "%clanname%",
        "%clanleadername%",
        "%taxpercent%",
        "%territory%",
        "%objectId%",
    ] {
        assert!(!html.contains(token), "{token} is still unfilled: {html}");
    }
}
