//! The html action registry, the NPC
//! StatusUpdate on MP spent, the visual id of another player's item rows and
//! headed teleports.

use super::*;
use data::appearance_data::AppearanceStone;
use data::model::inventory::ItemInstance;
use network::html_actions::{HtmlActionCache, HtmlActionScope};

const CID: u32 = 1;
const ME: i32 = 9501;
const SPOT: (i32, i32, i32) = (1000, 1000, 0);

/// `RequestBypassToServer` as the client sends it. (The shared `bypass` offers
/// the command on a page first.)
fn unoffered_bypass(world: &mut World, command: &str) {
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        world,
        CID,
        &bypass_body(command),
    );
}

fn page(world: &World, origin: i32, html: &str) {
    game_loop::helpers::send_to_client(world, CID, server_packets::npc_html_message(origin, html));
}

/// `HtmlUtil.buildHtmlActionCache`: every `bypass` (after `-h`, cut after a
/// `$`) and `link` action of a page is offered, bound to its origin.
#[test]
fn a_page_offers_its_bypasses_and_links() {
    let mut c = HtmlActionCache::default();
    c.on_send(
        &server_packets::npc_html_message(
            77,
            "<html><a action=\"bypass -h npc_77_Chat 1\">x</a>\
             <a action=\"BYPASS Quest Q1 ok\">y</a>\
             <edit var=\"v\"><button action=\"bypass -h voice .x $v\">\
             <a action=\"link default/a.htm\">z</a>\
             <a action=\"link ../etc\">w</a><a action=\"link \">e</a>\
             <a action=\"link default/b.htm\">f</a></html>",
        ),
        true,
    );
    assert_eq!(c.validate("npc_77_Chat 1"), 77);
    assert_eq!(c.validate("Quest Q1 ok"), 77);
    assert_eq!(c.validate("voice .x anything"), 77);
    assert_eq!(c.validate("link default/a.htm"), 77);
    // The anchors after a refused link path are still read (J, fixed).
    assert_eq!(c.validate("link default/b.htm"), 77);
    assert_eq!(c.validate("link ../etc"), -1);
    assert_eq!(c.validate("npc_77_Chat 2"), -1);
}

/// `AbstractHtmlPacket.runImpl`: the next page of a scope replaces the last;
/// the other scopes keep theirs; `disableValidation()` only clears.
#[test]
fn a_page_replaces_its_own_scope_only() {
    let mut c = HtmlActionCache::default();
    c.on_send(
        &server_packets::npc_html_message(5, "<a action=\"bypass a\">"),
        true,
    );
    c.on_send(
        &server_packets::tutorial_show_html("<a action=\"bypass t\">"),
        true,
    );
    c.on_send(
        &server_packets::npc_html_message_item(0, 1, "<a action=\"bypass i\">"),
        true,
    );
    c.on_send(
        &server_packets::npc_html_message(6, "<a action=\"bypass b\">"),
        true,
    );
    assert_eq!(c.validate("a"), -1);
    assert_eq!(c.validate("b"), 6);
    assert_eq!(c.validate("i"), 0);
    assert_eq!(c.validate("t"), 0);
    assert_eq!(c.last_origin(), 0);
    c.on_send(
        &server_packets::npc_html_message(6, "<a action=\"bypass c\">"),
        false,
    );
    assert_eq!(c.validate("b"), -1);
    assert_eq!(c.validate("c"), -1);
    c.clear(HtmlActionScope::TutorialHtml);
    assert_eq!(c.validate("t"), -1);
}

/// `RequestBypassToServer`: a command no page offered is dropped; once a
/// page sent to the player offers it, it runs.
#[test]
fn a_bypass_runs_only_once_a_page_offered_it() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    drain(&mut rx);

    unoffered_bypass(&mut world, "Link common/crafting_01.htm");
    assert!(drain(&mut rx).is_empty(), "never offered");

    page(
        &world,
        0,
        "<a action=\"bypass -h Link common/crafting_01.htm\">x</a>",
    );
    drain(&mut rx);
    unoffered_bypass(&mut world, "Link common/crafting_01.htm");
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::NPC_HTML_MESSAGE
    ));

    // The window the Link sent offers nothing, so the same command is
    // refused again.
    unoffered_bypass(&mut world, "Link common/crafting_01.htm");
    assert!(drain(&mut rx).is_empty(), "replaced by the next page");

    // A client-window command needs no page: the board opens.
    world.cfg.community_board.enabled = true;
    world.data.root = data::DIST_GAME.to_string();
    unoffered_bypass(&mut world, "_bbshome");
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::SHOW_BOARD
    ));
}

/// A page bound to an NPC is range-checked: once the player is out of
/// `INTERACTION_DISTANCE` of the origin, its buttons do nothing.
#[test]
fn a_bypass_from_an_npc_page_needs_the_npc_in_range() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Merchant");
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0 + 100, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    page(
        &world,
        npc,
        "<a action=\"bypass -h Link common/crafting_01.htm\">x</a>",
    );
    set_position(&mut world, ME, (SPOT.0 + 400, SPOT.1, SPOT.2));
    drain(&mut rx);
    unoffered_bypass(&mut world, "Link common/crafting_01.htm");
    assert!(drain(&mut rx).is_empty(), "out of range");

    set_position(&mut world, ME, SPOT);
    unoffered_bypass(&mut world, "Link common/crafting_01.htm");
    let html = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("a page");
    assert_eq!(
        i32::from_le_bytes([html[1], html[2], html[3], html[4]]),
        npc,
        "anchored on the page's origin"
    );
}

/// `RequestLinkHtml`: only a `link` a page offered is served.
#[test]
fn a_link_html_must_be_offered() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    drain(&mut rx);
    let link = bypass_body("default/x.htm");
    crate::game_loop::client::bypass::handle_request_link_html(&mut world, CID, &link);
    assert!(drain(&mut rx).is_empty(), "never offered");

    page(&world, 0, "<a action=\"link default/x.htm\">x</a>");
    drain(&mut rx);
    crate::game_loop::client::bypass::handle_request_link_html(&mut world, CID, &link);
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::NPC_HTML_MESSAGE
    ));
}

/// `TutorialClose`: the tutorial window's actions go with it.
#[test]
fn tutorial_close_clears_the_tutorial_actions() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    game_loop::helpers::send_to_client(
        &world,
        CID,
        server_packets::tutorial_show_html(
            "<a action=\"bypass -h tutorial_close\">x</a><a action=\"bypass -h player_help a\">",
        ),
    );
    drain(&mut rx);
    unoffered_bypass(&mut world, "tutorial_close");
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::TUTORIAL_CLOSE_HTML
    ));
    assert_eq!(
        world
            .clients
            .get(&CID)
            .and_then(|cs| cs.html_actions())
            .map(|c| c.borrow_mut().validate("player_help a")),
        Some(-1)
    );
}

/// `CreatureStatus.setCurrentMp` → `broadcastStatusUpdate`: an NPC spending
/// MP shows it; spending nothing sends nothing.
#[test]
fn an_npc_spending_mp_broadcasts_its_status() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Folk");
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    // The test template carries no MP; give it some to spend.
    let v = world.vitals_mut(npc);
    (v.max_mp, v.cur_mp) = (100, 100.0);
    drain(&mut rx);
    game_loop::helpers::spend_mp(&mut world, npc, 0.0);
    assert!(!has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::STATUS_UPDATE
    ));
    game_loop::helpers::spend_mp(&mut world, npc, 10.0);
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::STATUS_UPDATE
    ));
}

/// `new TradeItem(item, …)` copies `Item.getVisualId()`, which answers 0 when
/// the FIXED stone that set the look excludes the owner's race.
#[test]
fn another_players_item_row_carries_the_owners_visual_id() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    let race = world
        .objects
        .get_component::<Player>(&ME)
        .map(|p| p.race)
        .unwrap();
    let other = (0..6).map(race_at).find(|&r| r as i32 != race).unwrap();
    world.data.appearance.insert_for_test(AppearanceStone {
        id: 777,
        races: vec![other],
        ..Default::default()
    });
    let mut item = ItemInstance::new(5001, 6, 1);
    item.appearance.visual_id = 7000;
    item.appearance.stone_id = 777;
    let shown = game_loop::items::conditions::with_owner_visual(&world, ME, item);
    assert_eq!(
        shown.appearance.visual_id, 0,
        "the owner's race is excluded"
    );
    // An owner not in the world (`asPlayer()` null) keeps the stored look.
    let offline = game_loop::items::conditions::with_owner_visual(&world, 4242, item);
    assert_eq!(offline.appearance.visual_id, 7000);
}

fn race_at(r: i32) -> data::enums::Race {
    use data::enums::Race::*;
    [Human, Elf, DarkElf, Orc, Dwarf, Kamael][r as usize]
}

/// `teleToLocation(Location)` with a heading: `TeleportToLocation` carries
/// it and the player faces it after the move.
#[test]
fn a_headed_teleport_sends_and_sets_the_heading() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, ME, SPOT.0, SPOT.1, SPOT.2);
    drain(&mut rx);
    game_loop::death::teleport_player_headed(&mut world, ME, 2000, 2000, 0, 48891);
    let tele = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::TELEPORT_TO_LOCATION)
        .expect("teleport");
    assert_eq!(
        i32::from_le_bytes([tele[21], tele[22], tele[23], tele[24]]),
        48891
    );
    assert_eq!(
        world
            .objects
            .get_component::<data::model::components::space::Position>(&ME)
            .map(|p| p.heading),
        Some(48891)
    );
}
