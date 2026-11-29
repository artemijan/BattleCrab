//! `admin/quest_scripts.rs` — `AdminQuest`.

use super::*;

use crate::game_loop::quests;

struct Probe;
impl quests::QuestScript for Probe {
    fn id(&self) -> i32 {
        5
    }
    fn name(&self) -> &'static str {
        "Q00005_Probe"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00005_Probe"
    }
    fn start_npcs(&self) -> &[i32] {
        &[30001]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[30001, 30002]
    }
    fn quest_items(&self) -> &[i32] {
        &[57, 1060]
    }
    fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
        None
    }
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn quest_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(Probe)]));
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    drain(&mut rx);
    (world, rx)
}

/// **`//quest_info` needs its trailing space** and shows Java's rows.
#[test]
fn quest_info_follows_java() {
    let (mut world, mut rx) = quest_world();
    on_packet(&mut world, 1, build_admin("quest_info"));
    assert!(
        drain(&mut rx).is_empty(),
        "the bare command matches nothing"
    );
    on_packet(&mut world, 1, build_admin("quest_info Nope"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Couldn't find quest or script with name Nope !"]
    );
    on_packet(&mut world, 1, build_admin("quest_info Q00005_Probe"));
    let html = last_admin_html(&drain(&mut rx)).expect("npc-quests.htm");
    assert!(html.contains("ID:</font> <font color=00FF00>5</font>"));
    assert!(html.contains("Path:</font> <font color=00FF00>quests/Q00005_Probe</font>"));
    assert!(
        html.contains(
            "Events:</font> <font color=00FF00>2: ON_NPC_QUEST_START, ON_NPC_TALK</font>"
        )
    );
    assert!(html.contains("NPCs:</font> <font color=00FF00>2: 30001, 30002</font>"));
    assert!(
        html.contains("Items:</font> <font color=00FF00>2:57, 1060</font>"),
        "no space after the colon"
    );
    assert!(html.contains("admin_script_unload Q00005_Probe"));
}

/// **`//quest_reload` and `//script_unload` find by id or name**, and
/// unload takes the script out with its timers.
#[test]
fn reload_and_unload_follow_java() {
    let (mut world, mut rx) = quest_world();
    for cmd in [
        "quest_reload",
        "script_unload",
        "quest_reload Nope",
        "quest_reload 5",
        "quest_reload 99999999999",
    ] {
        on_packet(&mut world, 1, build_admin(cmd));
    }
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Usage: //quest_reload <questName> or <questId>",
            "Usage: //script_load path/to/script.java",
            "The script Nope couldn't be found!",
            "Script successfully reloaded.",
            "Exception during execution of  'admin_quest_reload 99999999999': java.lang.NumberFormatException: For input string: \"99999999999\"",
        ]
    );
    assert!(
        world.quests.by_name("Q00005_Probe").is_some(),
        "reloaded, still there"
    );

    on_packet(&mut world, 1, build_admin("script_unload Q00005_Probe"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Script successfully unloaded!"]
    );
    assert!(world.quests.by_name("Q00005_Probe").is_none());
    assert!(
        world.quests.scripts_for_npc(30001).is_empty(),
        "its listeners went with it"
    );
}

/// **`//script_dir` lists `data/scripts`**: the root's folders, a folder's
/// `..` link, `quests`' shortened names, and "Wrong path." for a missing one.
#[test]
fn script_dir_follows_java() {
    let (mut world, mut rx) = quest_world();
    on_packet(&mut world, 1, build_admin("script_dir"));
    let html = last_admin_html(&drain(&mut rx)).expect("scriptdirectory.htm");
    assert!(html.contains("<a action=\"bypass -h admin_script_dir quests\">quests</a><br1>"));

    on_packet(&mut world, 1, build_admin("script_dir quests"));
    let html = last_admin_html(&drain(&mut rx)).expect("scriptdirectory.htm");
    assert!(html.contains("quests (limited list - HTML too long)"));
    assert!(html.contains("<a action=\"bypass -h admin_script_dir \">..</a><br1>"));
    assert!(html.contains("admin_script_dir quests/Q10001_SedricksBestPupil\">Q10001</a>"));

    on_packet(&mut world, 1, build_admin("script_dir nope"));
    assert_eq!(texts(&drain(&mut rx)), vec!["Wrong path."]);

    on_packet(&mut world, 1, build_admin("script_load nope/Nope.java"));
    assert_eq!(texts(&drain(&mut rx)), vec!["Failed to load script!"]);
}

/// **A player target lists the player-wide scripts**; nothing targeted asks
/// for a target.
#[test]
fn show_quests_needs_a_target() {
    let (mut world, mut rx) = quest_world();
    on_packet(&mut world, 1, build_admin("show_quests"));
    assert_eq!(texts(&drain(&mut rx)), vec!["Get a target first."]);
}

/// **`//serverinfo` with no page is `setHtml`'s exception.**
#[test]
fn serverinfo_without_its_page_throws() {
    let (mut world, mut rx) = quest_world();
    world.data.root = "/nonexistent/".to_string();
    on_packet(&mut world, 1, build_admin("serverinfo"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![
            "Exception during execution of  'admin_serverinfo': java.lang.NullPointerException: Cannot invoke \"String.length()\" because \"html\" is null"
        ]
    );
}
