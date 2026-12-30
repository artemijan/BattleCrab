//! What a client may press: a script answers only through its own NPCs or the
//! page that carries its button, the tutorial window only what its page
//! offered, and no script shows a page the client made up.

use super::flood_tests::set_flood_config;
use super::*;
use crate::game_loop::quests::{self, process_script_event};
use data::model::components::player::{LastFolkNpc, LastQuestNpc};
use std::sync::Mutex;

const PLAYER: i32 = 3001;
/// The script's own NPC, and one it has nothing to do with.
const OWN: i32 = 900_001;
const FOREIGN: i32 = 900_002;
const OWN_ID: i32 = 30001;
const FOREIGN_ID: i32 = 30002;

type Log = Arc<Mutex<Vec<String>>>;

/// Logs every event with its NPC and, like many shipped scripts, answers with
/// the event itself as the page to show.
struct Echo(Log);

impl quests::QuestScript for Echo {
    fn id(&self) -> i32 {
        -3
    }
    fn name(&self) -> &'static str {
        "EchoTest"
    }
    fn html_dir(&self) -> &'static str {
        "village_master/ClanMaster"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OWN_ID]
    }
    fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
        None
    }
    fn on_event(&self, ctx: &mut quests::QuestCtx, event: &str) -> Option<String> {
        self.0.lock().unwrap().push(format!("{event} {}", ctx.npc));
        Some(event.to_string())
    }
}

fn echo_world() -> (World, UnboundedReceiver<bytes::Bytes>, Log) {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let log = Log::default();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(Echo(
        log.clone(),
    ))]));
    add_test_npc(&mut world, OWN, OWN_ID, "Folk", 5, 20, 0, 0);
    add_test_npc(&mut world, FOREIGN, FOREIGN_ID, "Folk", 5, 40, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);
    (world, rx, log)
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

fn send(world: &World, packet: Vec<u8>) {
    crate::game_loop::helpers::send_to_client(world, 1, packet);
}

/// The press as the client sends it, with no page recorded for it.
fn press(world: &mut World, command: &str) {
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(command),
    );
}

fn tutorial_press(world: &mut World, command: &str) {
    quests::handle_tutorial_bypass(world, 1, command, true);
}

#[test]
fn a_script_does_not_answer_through_a_foreign_npc() {
    let (mut world, _rx, log) = echo_world();
    world.objects.add_components(&PLAYER, LastFolkNpc(FOREIGN));
    process_script_event(&mut world, 1, PLAYER, "EchoTest", "ping");
    assert!(take(&log).is_empty(), "not its NPC");

    // The one talked to before it is, and stands in range too.
    world.objects.add_components(&PLAYER, LastQuestNpc(OWN));
    process_script_event(&mut world, 1, PLAYER, "EchoTest", "ping");
    assert_eq!(take(&log), [format!("ping {OWN}")]);

    world.objects.add_components(&PLAYER, LastFolkNpc(OWN));
    process_script_event(&mut world, 1, PLAYER, "EchoTest", "ping");
    assert_eq!(take(&log), [format!("ping {OWN}")]);
}

/// Quest pages and default chat pages carry other scripts' buttons (an
/// instance's entrance, say): the NPC whose page it was answers for them.
#[test]
fn a_page_may_carry_another_scripts_button() {
    let (mut world, _rx, log) = echo_world();
    world.objects.add_components(&PLAYER, LastFolkNpc(FOREIGN));
    let page = "<a action=\"bypass -h Script EchoTest ping\">Enter</a>";
    send(&world, server_packets::npc_html_message(FOREIGN, page));
    press(&mut world, "Script EchoTest ping");
    assert_eq!(take(&log), [format!("ping {FOREIGN}")]);

    let command = format!("npc_{FOREIGN}_Script EchoTest ping");
    let page = format!("<a action=\"bypass -h {command}\">Enter</a>");
    send(&world, server_packets::npc_html_message(FOREIGN, &page));
    press(&mut world, &command);
    assert_eq!(take(&log), [format!("ping {FOREIGN}")]);
}

#[test]
fn the_tutorial_window_runs_only_what_its_page_offered() {
    let (mut world, _rx, log) = echo_world();
    world.objects.add_components(&PLAYER, LastFolkNpc(OWN));
    let page = "<a action=\"bypass -h Script EchoTest ping\">x</a>";

    tutorial_press(&mut world, "Script EchoTest ping");
    assert!(take(&log).is_empty(), "no page is open");

    send(&world, server_packets::npc_html_message(OWN, page));
    tutorial_press(&mut world, "Script EchoTest ping");
    assert!(take(&log).is_empty(), "another window's page");

    send(&world, server_packets::tutorial_show_html(page));
    tutorial_press(&mut world, "Script EchoTest pong");
    assert!(take(&log).is_empty(), "not on the page");
    tutorial_press(&mut world, "Script EchoTest ping");
    assert_eq!(take(&log), [format!("ping {OWN}")]);
}

#[test]
fn tutorial_presses_charge_the_bypass_window() {
    let (mut world, _rx, log) = echo_world();
    set_flood_config(&mut world, "FloodProtectorServerBypassInterval = 6000\n");
    world.objects.add_components(&PLAYER, LastFolkNpc(OWN));
    let page = "<a action=\"bypass -h Script EchoTest ping\">x</a>";
    send(&world, server_packets::tutorial_show_html(page));
    // One that no page offered charges nothing.
    tutorial_press(&mut world, "Script EchoTest pong");
    tutorial_press(&mut world, "Script EchoTest ping");
    tutorial_press(&mut world, "Script EchoTest ping");
    assert_eq!(take(&log).len(), 1, "the second is inside the window");
}

#[test]
fn an_event_is_never_shown_as_html_nor_leaves_the_scripts_folder() {
    let (mut world, mut rx, log) = echo_world();
    world.objects.add_components(&PLAYER, LastFolkNpc(OWN));
    for event in [
        "<html><body><a action=\"bypass -h $\">x</a></body></html>",
        "../AllianceMaster/9001-01.htm",
    ] {
        process_script_event(&mut world, 1, PLAYER, "EchoTest", event);
        assert!(take(&log).is_empty(), "{event}");
        assert_eq!(any_html(&mut rx), "", "{event}");
    }
    process_script_event(&mut world, 1, PLAYER, "EchoTest", "9000-01.htm");
    assert!(!any_html(&mut rx).is_empty(), "a page of its own opens");
}

/// Each asked for a page one of its buttons opens, then for one it shows only
/// by its own choice.
#[test]
fn menu_scripts_show_only_the_pages_their_buttons_open() {
    for (script, npc_id, offered, hidden) in [
        ("Jinia", 32781, "32781-05.html", "32781-04.html"),
        ("ClanMaster", 30026, "9000-06.htm", "9000-04-no.htm"),
        ("AllianceMaster", 30026, "9001-02.htm", "9001-04.htm"),
        ("MentorGuide", 33587, "33587-02.htm", "33587-04.htm"),
        ("WeaverOlf", 32610, "32610-2.htm", "32610-low.htm"),
    ] {
        let (mut world, _db_rx, _link_rx) = quest_test_world();
        add_test_npc(&mut world, OWN, npc_id, "Folk", 5, 20, 0, 0);
        let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
        world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .clan_id = 7;
        world.objects.add_components(&PLAYER, LastFolkNpc(OWN));
        drain(&mut rx);
        process_script_event(&mut world, 1, PLAYER, script, offered);
        assert!(!any_html(&mut rx).is_empty(), "{script} {offered}");
        process_script_event(&mut world, 1, PLAYER, script, hidden);
        assert_eq!(any_html(&mut rx), "", "{script} {hidden}");
    }
}
