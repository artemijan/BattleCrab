//! Round 14, network batch 6: NPC dialogs, quests, html, messages and scenes —
//! `AbstractHtmlPacket.setHtml`, `RequestLinkHtml`, the `RequestBypassToServer`
//! routes (`link`/`script` by first word, `come_here`), `NpcSay`'s display id
//! and 1250 radius, the type-1 `ExShowScreenMessage`, `SystemMessage`'s byte
//! parameter, the shared `MovieHolder` escape vote and the `Movie` table.

use super::*;

use data::model::components::space::InMovie;
use network::server_packets::SmParam;

const CID: u32 = 1;
const PLAYER: i32 = 9401;
const SPOT: (i32, i32, i32) = (1000, 1000, 0);

fn html_of(pkt: &[u8]) -> String {
    decode_npc_html(pkt).expect("an NpcHtmlMessage")
}

pub(crate) fn npc_say_ids(out: &[Vec<u8>]) -> Vec<i32> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::NPC_SAY)
        .map(|p| i32::from_le_bytes(p[9..13].try_into().unwrap()))
        .collect()
}

// ---------------------------------------------------------------------------
// AbstractHtmlPacket.setHtml
// ---------------------------------------------------------------------------

/// A body with no `<html` in it is wrapped in `<html><body>…</body></html>`;
/// a document, a client page (`..\L2…`) and the never-set empty html are sent
/// as they are.
#[test]
fn set_html_wraps_a_bare_body() {
    let bare = server_packets::npc_html_message(5, "You are too far away.");
    assert_eq!(
        html_of(&bare),
        "<html><body>You are too far away.</body></html>"
    );
    let doc = "<html><body>hi</body></html>";
    assert_eq!(html_of(&server_packets::npc_html_message(5, doc)), doc);
    assert_eq!(html_of(&server_packets::npc_html_message(5, "")), "");

    let page = server_packets::tutorial_show_client_page("..\\L2Text\\QT_001.htm");
    let mut r = commons::network::PacketReader::new(&page[1..]);
    r.read_i32();
    assert_eq!(r.read_string().as_deref(), Some("..\\L2Text\\QT_001.htm"));
}

/// Past 17 200 chars the html is clipped and not wrapped, as in Java.
#[test]
fn set_html_clips_without_wrapping() {
    let long = "x".repeat(17_300);
    let html = html_of(&server_packets::npc_html_message(0, &long));
    assert_eq!(html.chars().count(), 17_200);
    assert!(!html.starts_with("<html"));
}

// ---------------------------------------------------------------------------
// RequestLinkHtml
// ---------------------------------------------------------------------------

/// A page that does not exist answers `setFile`'s "My Text is missing"
/// window instead of nothing.
#[test]
fn link_html_to_a_missing_page_says_so() {
    let (mut world, ..) = quest_test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    drain(&mut rx);
    offer_html_action(&world, CID, "link default/no_such_page.htm");
    super::super::client::bypass::handle_request_link_html(
        &mut world,
        CID,
        &bypass_body("default/no_such_page.htm"),
    );
    assert_eq!(
        served_html(&mut rx).as_deref(),
        Some("<html><body>My Text is missing:<br>data/html/default/no_such_page.htm</body></html>")
    );
}

/// The origin check is `isInsideRangeOfObjectId` — distance only: a seated
/// player next to the NPC still gets the page, one 300 away does not.
#[test]
fn link_html_checks_range_only() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Merchant");
    let mut rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0 + 100, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    drain(&mut rx);
    offer_html_action(&world, CID, "link common/attribute_info.htm");
    let link = bypass_body("common/attribute_info.htm");
    super::super::client::bypass::handle_request_link_html(&mut world, CID, &link);
    assert!(served_html(&mut rx).is_some(), "a page despite the store");

    set_position(&mut world, PLAYER, (SPOT.0 + 400, SPOT.1, SPOT.2));
    super::super::client::bypass::handle_request_link_html(&mut world, CID, &link);
    assert!(served_html(&mut rx).is_none(), "out of range");
}

// ---------------------------------------------------------------------------
// RequestBypassToServer
// ---------------------------------------------------------------------------

/// `BypassHandler` keys on the lower-cased first word: `link <page>` reaches
/// the Link handler with the last-clicked NPC as its origin, like `Link`.
#[test]
fn lower_case_link_bypass_keeps_its_npc() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Merchant");
    let mut rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0 + 100, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    drain(&mut rx);
    handle_request_bypass_to_server(
        &mut world,
        CID,
        &bypass_body("link common/attribute_info.htm"),
    );
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .expect("the page");
    assert_eq!(i32::from_le_bytes(pkt[1..5].try_into().unwrap()), npc);
}

/// A GM's `come_here` makes the targeted NPC walk over; an ordinary
/// player's does nothing.
#[test]
fn come_here_calls_the_targeted_npc_over() {
    let (mut world, ..) = quest_test_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    register_npc_kind(&mut world, 30001, "Merchant");
    let _rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0 + 600, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    world.objects.add_components(&PLAYER, TargetRef(Some(npc)));
    let intention = |world: &World| {
        world
            .objects
            .get_component::<NpcAi>(&npc)
            .map(|ai| ai.intention)
    };

    handle_request_bypass_to_server(&mut world, CID, &bypass_body("come_here"));
    assert_ne!(intention(&world), Some(NpcIntention::MoveTo), "not a GM");

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .access_level = world.data.admin.highest_level();
    handle_request_bypass_to_server(&mut world, CID, &bypass_body("come_here"));
    assert_eq!(intention(&world), Some(NpcIntention::MoveTo));
}

// ---------------------------------------------------------------------------
// NpcSay
// ---------------------------------------------------------------------------

/// `NpcSay(npc, …)` names the speaker by the template's display id.
#[test]
fn npc_say_uses_the_display_id() {
    let (mut world, ..) = quest_test_world();
    let mut t = data::npc_data::default_template(900_100);
    t.type_name = "Folk".into();
    t.display_id = 22_228;
    world.data.npc_data.insert_for_test(t);
    let mut rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 900_100, SPOT.0 + 100, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    drain(&mut rx);
    game_loop::npc::say::npc_say(&world, npc, 1_800_001);
    assert_eq!(npc_say_ids(&drain(&mut rx)), vec![1_000_000 + 22_228]);
}

/// `broadcastSay(NPC_GENERAL, npcStringId)` reaches the known players within
/// 1250 only; a shout reaches every known player.
#[test]
fn npc_general_say_carries_1250() {
    let (mut world, ..) = quest_test_world();
    register_npc_kind(&mut world, 30001, "Folk");
    let mut near = ingame_player(&mut world, CID, PLAYER, SPOT.0 + 1000, SPOT.1, SPOT.2);
    let mut far = ingame_player(&mut world, 2, PLAYER + 1, SPOT.0 + 1800, SPOT.1, SPOT.2);
    let npc = game_loop::npc::spawn::spawn_npc_at(&mut world, 30001, SPOT.0, SPOT.1, SPOT.2, 0)
        .expect("spawned");
    drain(&mut near);
    drain(&mut far);

    game_loop::npc::say::npc_say(&world, npc, 1_800_001);
    assert_eq!(npc_say_ids(&drain(&mut near)).len(), 1);
    assert!(npc_say_ids(&drain(&mut far)).is_empty(), "past 1250");

    game_loop::npc::say::npc_say_typed(&world, npc, 23, 1_800_001);
    assert_eq!(npc_say_ids(&drain(&mut near)).len(), 1);
    assert_eq!(npc_say_ids(&drain(&mut far)).len(), 1, "a shout carries");
}

// ---------------------------------------------------------------------------
// ExShowScreenMessage / SystemMessage
// ---------------------------------------------------------------------------

/// The `(text, position, time, size, fade, showEffect)` overload is type 1
/// with its own size, effect and fade fields.
#[test]
fn styled_screen_message_layout() {
    let p = server_packets::ex_show_screen_message_styled("Go!", 2, 5000, 1, true, true);
    let int = |i: usize| i32::from_le_bytes(p[3 + 4 * i..7 + 4 * i].try_into().unwrap());
    // type, sysMessageId, position, font size, font type, colour, shadow, effect, time, fade, npcString
    let fields: Vec<i32> = (0..11).map(int).collect();
    assert_eq!(fields, vec![1, -1, 2, 1, 0, 0, 0, 1, 5000, 1, -1]);
    let mut r = commons::network::PacketReader::new(&p[47..]);
    assert_eq!(r.read_string().as_deref(), Some("Go!"));
}

/// `addByte` is parameter type 20 with a one-byte value.
#[test]
fn byte_parameter_is_one_byte() {
    let p = server_packets::system_message_with(3749, &[SmParam::Byte(10)]);
    assert_eq!(&p[3..], &[1, 20, 10]);
}

// ---------------------------------------------------------------------------
// Movies
// ---------------------------------------------------------------------------

fn in_movie(world: &World, oid: i32) -> bool {
    world.objects.has_component::<InMovie>(&oid)
}

/// A movie shared by three players stops for all of them once two have
/// pressed Esc (`votes * 100 / players >= 50`), not on the first press; a
/// second press by the same player does not count twice.
#[test]
fn shared_movie_ends_on_half_the_votes() {
    let (mut world, ..) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 9411, SPOT.0, SPOT.1, SPOT.2);
    let _b = ingame_player(&mut world, 2, 9412, SPOT.0 + 50, SPOT.1, SPOT.2);
    let _c = ingame_player(&mut world, 3, 9413, SPOT.0 + 100, SPOT.1, SPOT.2);
    let players = [9411, 9412, 9413];
    game_loop::admin::effects::play_movie_group(&mut world, &players, 1);
    assert!(players.iter().all(|&p| in_movie(&world, p)));

    game_loop::admin::effects::handle_escape_scene(&mut world, 1);
    game_loop::admin::effects::handle_escape_scene(&mut world, 1);
    assert!(players.iter().all(|&p| in_movie(&world, p)), "1 of 3");

    game_loop::admin::effects::handle_escape_scene(&mut world, 2);
    assert!(players.iter().all(|&p| !in_movie(&world, p)), "2 of 3");
}

/// A solo movie stops on its viewer's own Esc; a non-escapable one does not.
#[test]
fn solo_movie_escape() {
    let (mut world, ..) = quest_test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    game_loop::admin::effects::play_movie(&mut world, PLAYER, 15); // SC_BOSS_FREYA_OPENING
    game_loop::admin::effects::handle_escape_scene(&mut world, CID);
    assert!(in_movie(&world, PLAYER), "not escapable");
    world.objects.remove_component::<InMovie>(&PLAYER);

    game_loop::admin::effects::play_movie(&mut world, PLAYER, 1);
    game_loop::admin::effects::handle_escape_scene(&mut world, CID);
    assert!(!in_movie(&world, PLAYER));
}

/// The Ramona, Helios, Messiah and Antharas movies are in the table, so they
/// are escapable like Java's `Movie` rows say.
#[test]
fn late_movies_are_escapable() {
    let (mut world, ..) = quest_test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    for movie in [119, 120, 121, 122, 128, 138, 139] {
        game_loop::admin::effects::play_movie(&mut world, PLAYER, movie);
        assert_eq!(
            world
                .objects
                .get_component::<InMovie>(&PLAYER)
                .map(|m| m.escapable),
            Some(true),
            "movie {movie}"
        );
        game_loop::admin::effects::handle_escape_scene(&mut world, CID);
        assert!(!in_movie(&world, PLAYER));
    }
}
