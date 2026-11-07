//! Multilingual support: the player's language (`Player.setLang`), the
//! `.lang` voiced command, and the write-time localisation of what a client
//! of that language is sent (`data::localisation`), against the dist `el`
//! files.

use std::sync::Arc;

use super::*;
use crate::config::MultilingualConfig;
use crate::data::localisation::Localisations;
use crate::enums::ChatType;
use crate::game_loop::helpers;
use crate::game_loop::social::{chat, lang};

const WOLF: i32 = 20120;

/// `MultiLangEnable` with the dist's `en;el`, and the tables the boot loads.
fn enable(world: &mut World) {
    let cfg = MultilingualConfig {
        enable: true,
        ..MultilingualConfig::load_from(crate::data::DIST_GAME)
    };
    world.localisations = Arc::new(Localisations::load(crate::data::DIST_GAME, &cfg, "en"));
    world.cfg.multilingual = cfg;
    world.data.root = crate::data::DIST_GAME.to_string();
}

fn say(world: &mut World, client_id: u32, text: &str) {
    chat::handle_say2(
        world,
        client_id,
        &say2_body(text, ChatType::General.client_id(), None),
    );
}

fn lang_of(world: &World, oid: i32) -> Option<String> {
    world
        .objects
        .get_component::<Player>(&oid)
        .and_then(|p| p.lang.clone())
}

fn session_lang(world: &World, client_id: u32) -> Option<String> {
    world
        .clients
        .get(&client_id)?
        .recipient()
        .map(|r| r.lang.clone())
}

fn pages(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| decode_npc_html(p)).collect()
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// `s` as UTF-16LE somewhere in the packet.
fn has_utf16(pkt: &[u8], s: &str) -> bool {
    let needle: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    pkt.windows(needle.len()).any(|w| w == needle)
}

/// Without `MultiLangEnable` there is no `.lang`: the line is said aloud.
/// With it, the list page has a button per allowed language.
#[test]
fn the_command_needs_multilang_and_lists_the_languages() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut other = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    drain(&mut rx);
    drain(&mut other);

    say(&mut world, 1, ".lang");
    assert!(
        drain(&mut other)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2)
    );
    assert_eq!(lang_of(&world, 5001), None);

    enable(&mut world);
    say(&mut world, 1, ".lang");
    let page = pages(&drain(&mut rx)).pop().expect("the language list");
    assert!(page.contains("value=\"EN\" action=\"bypass -h voice .lang en\""));
    assert!(page.contains("value=\"EL\" action=\"bypass -h voice .lang el\""));
    assert!(!page.contains("%list%"));
}

/// `.lang el`: the player and its session take the language, the Ok page is
/// read from `data/lang/el/`, and every localised NPC is deleted for the
/// player and its `NpcInfo` sent again, in Greek, a second later.
#[test]
fn setting_a_language_relocalises_the_world_for_the_player() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    add_test_npc(&mut world, NPC_OID, WOLF, "Monster", 5, 120, 200, 0);
    enable(&mut world);
    drain(&mut rx);

    say(&mut world, 1, ".lang el");
    let out = drain(&mut rx);
    assert_eq!(lang_of(&world, 5001).as_deref(), Some("el"));
    assert_eq!(session_lang(&world, 1).as_deref(), Some("el"));
    assert!(
        pages(&out)
            .iter()
            .any(|p| p.contains("Η γλώσσα επιλέχθηκε"))
    );
    assert!(out.iter().any(|p| {
        p[0] == server_packets::opcodes::DELETE_OBJECT && p[1..5] == NPC_OID.to_le_bytes()
    }));
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_INFO)
    );

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    let info = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_INFO)
        .expect("NpcInfo a second later");
    assert!(has_utf16(&info, "Λύκος"));
}

/// A code that is not allowed still resets the language, to the default,
/// before the error page; the session follows.
#[test]
fn a_bad_code_resets_to_the_default() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    drain(&mut rx);

    say(&mut world, 1, ".lang EL");
    let out = drain(&mut rx);
    assert_eq!(lang_of(&world, 5001).as_deref(), Some("en"));
    assert_eq!(session_lang(&world, 1), None);
    let page = pages(&out).pop().expect("the error page");
    assert!(!page.contains("My Text is missing"));
}

/// A system message with an `el` translation reaches an `el` client as
/// that text; an `en` client gets it as built.
#[test]
fn a_system_message_is_rewritten_for_the_players_language() {
    let (mut world, ..) = test_world();
    let mut el = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut en = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    say(&mut world, 2, ".lang en");
    drain(&mut el);
    drain(&mut en);

    helpers::send_sm_bare_to_player(&world, 5001, crate::network::enter_world::SM_WELCOME);
    helpers::send_sm_bare_to_player(&world, 5002, crate::network::enter_world::SM_WELCOME);
    assert_eq!(
        texts(&drain(&mut el)),
        ["Καλωσόρισες στον κόσμο του Lineage II."]
    );
    assert!(has_system_message(
        &drain(&mut en),
        crate::network::enter_world::SM_WELCOME
    ));
}

/// Java's broadcast cache: one packet sent to several clients is written
/// once, in the first recipient's language, and every client gets those
/// bytes.
#[test]
fn a_broadcast_is_written_once_for_everyone() {
    let (mut world, ..) = test_world();
    let mut el = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut en = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    drain(&mut el);
    drain(&mut en);

    world.broadcast_to_all_online(&server_packets::system_message_with(
        crate::network::enter_world::SM_WELCOME,
        &[],
    ));
    let (a, b) = (drain(&mut el), drain(&mut en));
    assert_eq!(a.len(), 1);
    assert_eq!(a, b);
}

/// `sendMessage` text goes through the player's `SendMessageLocalisation`.
#[test]
fn send_message_text_is_localised() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    drain(&mut rx);

    helpers::send_message(&world, 1, "Entering world in Invisible mode.");
    helpers::send_message(&world, 1, "Not in the table.");
    assert_eq!(
        texts(&drain(&mut rx)),
        [
            "Είσοδος στον κόσμο σε Αόρατη κατάσταση.",
            "Not in the table."
        ]
    );
}

/// The damage lines name an NPC in the viewer's language.
#[test]
fn an_npc_is_named_in_the_viewers_language() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let _en = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    add_test_npc(&mut world, NPC_OID, WOLF, "Monster", 5, 120, 200, 0);
    let plain = lang::creature_name_for(&world, 5001, NPC_OID);
    enable(&mut world);
    assert_eq!(lang::creature_name_for(&world, 5001, NPC_OID), plain);
    say(&mut world, 1, ".lang el");
    drain(&mut rx);
    assert_eq!(lang::creature_name_for(&world, 5001, NPC_OID), "Λύκος");
    assert_eq!(lang::creature_name_for(&world, 5002, NPC_OID), plain);
}

/// The stored language is the one `setLang` chose, and a stored language
/// that is not allowed loads as the default.
#[test]
fn the_language_is_stored_and_checked_on_load() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    drain(&mut rx);
    let p = world.objects.get_component::<Player>(&5001).unwrap();
    let pos = world.objects.get_component::<Position>(&5001).unwrap();
    let vitals = world.objects.get_component::<Vitals>(&5001).unwrap();
    let pvitals = world.objects.get_component::<PlayerVitals>(&5001).unwrap();
    assert_eq!(
        db::PlayerSnapshot::of(p, pos, vitals, pvitals)
            .language
            .as_deref(),
        Some("el")
    );

    let cfg = &world.cfg.multilingual;
    assert_eq!(lang::resolve(cfg, Some("el")), (Some("el".into()), true));
    assert_eq!(lang::resolve(cfg, Some("fr")), (Some("en".into()), false));
    assert_eq!(lang::resolve(cfg, None), (Some("en".into()), false));
    let off = MultilingualConfig::default();
    assert_eq!(lang::resolve(&off, Some("el")), (None, false));
}

/// Where Java sends one packet to each player in turn
/// (`World.getPlayers().forEach(sendPacket)`), each client gets it in its
/// own language, unlike a broadcast.
#[test]
fn a_send_to_each_player_is_written_per_language() {
    let (mut world, ..) = test_world();
    let mut el = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut en = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    enable(&mut world);
    say(&mut world, 1, ".lang el");
    drain(&mut el);
    drain(&mut en);

    world.send_to_all_online(&server_packets::system_message_with(
        crate::network::enter_world::SM_WELCOME,
        &[],
    ));
    assert_eq!(
        texts(&drain(&mut el)),
        ["Καλωσόρισες στον κόσμο του Lineage II."]
    );
    assert!(has_system_message(
        &drain(&mut en),
        crate::network::enter_world::SM_WELCOME
    ));
}
