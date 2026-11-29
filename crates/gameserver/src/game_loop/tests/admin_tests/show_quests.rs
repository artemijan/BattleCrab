//! `admin/quests.rs` — `AdminShowQuests`.

use super::*;

use crate::game_loop::quests;
use crate::model::components::social::Quests;
use crate::model::quest::state;

struct Probe;
impl quests::QuestScript for Probe {
    fn id(&self) -> i32 {
        7
    }
    fn name(&self) -> &'static str {
        "Q00007_Probe"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00007_Probe"
    }
    fn start_npcs(&self) -> &[i32] {
        &[30001]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[30001]
    }
    fn on_talk(&self, _ctx: &mut quests::QuestCtx) -> Option<String> {
        None
    }
}

const Q: &str = "Q00007_Probe";

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

struct Setup {
    world: World,
    gm: UnboundedReceiver<bytes::Bytes>,
    target: UnboundedReceiver<bytes::Bytes>,
    name: String,
}

fn setup() -> Setup {
    let (mut world, ..) = admin_world();
    world.quests = Arc::new(quests::QuestRegistry::new(vec![Arc::new(Probe)]));
    let mut gm = ingame_player_access(&mut world, 1, 7821, 100);
    let mut target = ingame_player_access(&mut world, 2, 7822, 0);
    let name = world
        .objects
        .get_component::<Player>(&7822)
        .unwrap()
        .name
        .clone();
    drain(&mut gm);
    drain(&mut target);
    Setup {
        world,
        gm,
        target,
        name,
    }
}

fn quest(world: &World) -> Option<crate::model::quest::QuestState> {
    world
        .objects
        .get_component::<Quests>(&7822)
        .unwrap()
        .0
        .get(Q)
        .cloned()
}

/// **No player is `INVALID_TARGET`**, and only the bare command reads the
/// GM's target.
#[test]
fn the_target_is_the_named_player_or_the_bare_commands_target() {
    let mut s = setup();
    on_packet(&mut s.world, 1, build_admin("charquestmenu"));
    let pkts = drain(&mut s.gm);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::INVALID_TARGET)
    );
    on_packet(&mut s.world, 1, build_admin("charquestmenu Nobody"));
    let pkts = drain(&mut s.gm);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::INVALID_TARGET)
    );
    set_target(&mut s.world, 1, 7821, Some(7822));
    on_packet(&mut s.world, 1, build_admin("charquestmenu"));
    let html = last_admin_html(&drain(&mut s.gm)).expect("first menu");
    assert!(html.contains(&format!(
        "Quest Menu for <font color=\"LEVEL\">{}</font> (ID:7822)",
        s.name
    )));
    // An unknown mode is the first menu too.
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {} 9", s.name)),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("first menu");
    assert!(html.contains("Manual Edit by Quest number"));
}

/// **`state CREATE` takes a quest number** and starts it at cond 1; a var
/// edit on a quest the player hasn't got is refused.
#[test]
fn create_then_edit_vars() {
    let mut s = setup();
    let n = s.name.clone();
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} cond 3")),
    );
    assert_eq!(
        texts(&drain(&mut s.gm)),
        vec![format!("Player has not created {Q}")]
    );
    // A name with CREATE is the NumberFormatException.
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} state CREATE")),
    );
    let t = texts(&drain(&mut s.gm));
    assert!(t[0].contains("NumberFormatException"), "{t:?}");

    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} 7 state CREATE")),
    );
    let qs = quest(&s.world).expect("created");
    assert_eq!(qs.state, state::STARTED);
    assert_eq!(qs.cond(), 1);
    let to_target = drain(&mut s.target);
    assert!(
        to_target
            .iter()
            .any(|p| p[0] == server_packets::opcodes::QUEST_LIST)
    );
    let gm = drain(&mut s.gm);
    assert_eq!(texts(&gm), vec![String::new()], "the empty sendMessage");
    let html = last_admin_html(&gm).expect("editor");
    assert!(
        html.contains("State: <font color=\"LEVEL\">STARTED</font>"),
        "{html}"
    );
    assert!(html.contains("<td>cond</td><td>1</td>"), "{html}");
    assert!(html.contains("width=120"), "{html}");

    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} cond 3")),
    );
    assert_eq!(quest(&s.world).unwrap().cond(), 3);
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} foo bar")),
    );
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} foo delete")),
    );
    assert!(!quest(&s.world).unwrap().vars.contains_key("foo"));
    // Four words do nothing at all.
    drain(&mut s.gm);
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} cond")),
    );
    assert!(drain(&mut s.gm).is_empty());
}

/// **The lists and the `custom` editor** follow Java's pages.
#[test]
fn lists_and_custom_editor() {
    let mut s = setup();
    let n = s.name.clone();
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 7 custom")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("custom");
    assert!(
        html.contains("State: <font color=\"LEVEL\">N/A</font>"),
        "{html}"
    );
    assert!(
        html.contains(&format!("admin_setcharquest {n} 7 state CC")),
        "{html}"
    );
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 99 custom")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("custom");
    assert!(html.contains("doesn't exist!"), "{html}");
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} x custom")),
    );
    assert_eq!(texts(&drain(&mut s.gm)), vec!["There was an error."]);

    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} 7 state CREATE")),
    );
    drain(&mut s.gm);
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 7 custom")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("custom");
    assert!(
        html.contains("width=100") && html.contains("STARTED"),
        "{html}"
    );
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 1")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("var list");
    assert!(
        html.contains("Quests with state: <font color=\"LEVEL\">Started</font>"),
        "{html}"
    );
    assert!(
        html.contains(&format!("admin_charquestmenu {n} {Q}\">{Q}</a>")),
        "{html}"
    );
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 2")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("var list");
    assert!(!html.contains(Q), "{html}");
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("charquestmenu {n} 3")),
    );
    let html = last_admin_html(&drain(&mut s.gm)).expect("full list");
    assert!(
        html.contains("Full Quest List") && html.contains(Q),
        "{html}"
    );
}

/// **`COMPLETED` needs its fifth word**, then completes; `DELETE` drops it.
#[test]
fn complete_and_delete() {
    let mut s = setup();
    let n = s.name.clone();
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} 7 state CREATE")),
    );
    drain(&mut s.gm);
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} state COMPLETED")),
    );
    let t = texts(&drain(&mut s.gm));
    assert!(t[0].contains("\"val[3]\" is null"), "{t:?}");
    assert_eq!(quest(&s.world).unwrap().state, state::STARTED);
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} state COMPLETED 0")),
    );
    let qs = quest(&s.world).unwrap();
    assert_eq!(qs.state, state::COMPLETED);
    assert!(qs.vars.is_empty());
    let html = last_admin_html(&drain(&mut s.gm)).expect("editor");
    assert!(html.contains("COMPLETED"), "{html}");
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} {Q} state DELETE")),
    );
    assert!(quest(&s.world).is_none());
    drain(&mut s.target);
    drain(&mut s.gm);
    // The `Create & Complete` button is dead: only `CREATE` makes the missing
    // state, so `CC` on a quest number finds none.
    on_packet(
        &mut s.world,
        1,
        build_admin(&format!("setcharquest {n} 7 state CC")),
    );
    assert_eq!(texts(&drain(&mut s.gm)), vec!["Player has not created 7"]);
    assert!(quest(&s.world).is_none());
}
