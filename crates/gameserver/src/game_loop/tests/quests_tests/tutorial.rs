//! The newbie guide's chat window and the NPC radar the guide points at.

use super::*;

/// Register a Newbie Guide (30598, Talking Island / Human) as a live NPC,
/// with the `<race>HUMAN</race>` its dist template declares.
fn add_newbie_guide(world: &mut World) {
    let mut t = crate::data::npc_data::default_template(30598);
    t.type_name = "Folk".into();
    t.name = "Newbie Guide".into();
    t.race = Some(0); // HUMAN
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, NPC_OID, 30598, "Folk", 70, 0, 0, 0);
}

/// `NewbieGuide.onFirstTalk`: an `addFirstTalkId` script owns the whole chat
/// window. Without the first-talk route the guide has no
/// `data/html/default/30598.htm`, so it degrades to `npcdefault.htm`'s lone
/// "Quest" button — the four-entry menu below is the regression guard.
/// The support-magic entry needs `MaxNewbieBuffLevel` above 0 (see
/// [`newbie_guide_cuts_support_magic_at_level_zero`]).
#[test]
fn newbie_guide_first_talk_replaces_the_default_chat_window() {
    let (mut world, ..) = quest_test_world();
    world.cfg.character.max_newbie_buff_level = 40;
    add_newbie_guide(&mut world);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    // First click targets, second interacts (Java `Player.doInteract`).
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("guide window");
    assert!(html.contains("Ask for an advice"), "advice entry: {html}");
    assert!(
        html.contains("Quest NpcLocationInfo"),
        "npc-location entry: {html}"
    );
    assert!(
        html.contains("Link default/SupportMagic.htm"),
        "support-magic entry: {html}"
    );
    assert!(
        html.contains("action=\"bypass -h Quest\">Quest"),
        "quest entry: {html}"
    );
    assert!(
        !html.contains("I have nothing to say"),
        "not the npcdefault fallback: {html}"
    );
}

/// `MaxNewbieBuffLevel = 0` (this dist): the guide sends its page with
/// `SUPPORT_MAGIC_STRING` cut out, on first talk and on the `0` event alike.
#[test]
fn newbie_guide_cuts_support_magic_at_level_zero() {
    let (mut world, ..) = quest_test_world();
    assert_eq!(world.cfg.character.max_newbie_buff_level, 0);
    add_newbie_guide(&mut world);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("guide window");
    assert!(html.contains("Ask for an advice"), "the menu: {html}");
    assert!(!html.contains("SupportMagic.htm"), "entry cut: {html}");
}

/// The race gate: a guide only advises its own race (`npc.getRace() !=
/// player.getRace()` → `-no.htm`).
#[test]
fn newbie_guide_turns_away_other_races() {
    let (mut world, ..) = quest_test_world();
    add_newbie_guide(&mut world);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .race = 1; // ELF
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("refusal window");
    assert!(!html.contains("Ask for an advice"), "menu withheld: {html}");
}

/// The advice pages: `Quest NewbieGuide <n>` picks `<npcId>-<n><m|f>.htm`,
/// `f` for the fighter class this test's player carries. Event `0` returns
/// to the menu.
#[test]
fn newbie_guide_advice_pages_follow_the_class_suffix() {
    let (mut world, ..) = quest_test_world();
    add_newbie_guide(&mut world);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.add_components(&3001, LastFolkNpc(NPC_OID));
    drain(&mut rx);

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script NewbieGuide 1"));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("advice page");
    assert!(
        html.contains("What should I do now?"),
        "30598-1f.htm: {html}"
    );

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script NewbieGuide 0"));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("menu");
    assert!(
        html.contains("Ask for an advice"),
        "back to the menu: {html}"
    );
}

/// `NpcLocationInfo`: the bare bypass opens the profession list, a page name
/// navigates, and a whitelisted npc id drops a radar marker on its spawn.
#[test]
fn npc_location_info_marks_the_requested_npc_on_the_radar() {
    let (mut world, ..) = quest_test_world();
    add_newbie_guide(&mut world);
    // Gatekeeper Roxxy — a whitelisted target, spawned so the lookup lands.
    add_test_npc(
        &mut world,
        NPC_OID + 1,
        30006,
        "Teleporter",
        70,
        500,
        600,
        700,
    );
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.add_components(&3001, LastFolkNpc(NPC_OID));
    drain(&mut rx);

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script NpcLocationInfo"));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("profession list");
    assert!(html.contains("Teleporter"), "30598.htm: {html}");

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("Script NpcLocationInfo 30598-1.htm"),
    );
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("teleporter page");
    assert!(html.contains("Gatekeeper Roxxy"), "30598-1.htm: {html}");

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script NpcLocationInfo 30006"));
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("MoveToLoc page");
    assert!(
        html.contains("direction of the arrow"),
        "MoveToLoc.htm: {html}"
    );
    // `Radar.addMarker` sends a *pair*: `RadarControl(2, 2, …)` clears whatever
    // marker already stands at the spot, then `(0, 1, …)` shows the new one.
    // This assertion used to be a bare "some RadarControl arrived", which is
    // why it kept passing while `add_radar` sent only the second leg — the
    // community-board path sent both and the quest path did not. Assert the
    // shape, not its presence.
    let legs = radar_markers(&pkts);
    assert_eq!(legs.len(), 2, "addMarker sends two RadarControl packets");
    assert_eq!(legs[0], (2, 2, 500, 600, 700), "clear leg, at the spawn");
    assert_eq!(legs[1], (0, 1, 500, 600, 700), "show leg, at the spawn");

    // Off-whitelist id: Java returns null, so nothing is sent.
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script NpcLocationInfo 99999"));
    assert!(drain(&mut rx).is_empty(), "no window for an unlisted npc");
}
