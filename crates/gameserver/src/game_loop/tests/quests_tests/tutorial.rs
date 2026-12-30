//! Salvation's first-login tutorial window (`ai/others/Tutorial`).

use super::*;

/// 26 s and 0.5 s at the 100 ms tick.
const INTRO_TICKS: u64 = 260;
const STEP_TICKS: u64 = 5;

fn tutorial_show_id(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_TUTORIAL_SHOW_ID
        })
        .map(|p| i32::from_le_bytes([p[3], p[4], p[5], p[6]]))
        .collect()
}

fn tutorial_packet(opcode: u8, bypass: &str) -> Vec<u8> {
    let mut body = PacketWriter::new();
    if opcode == cp::opcodes::REQUEST_TUTORIAL_LINK_HTML {
        body.write_i32(0);
    }
    body.write_string(bypass);
    [vec![opcode], body.into_bytes()].concat()
}

/// The intro page is open in the tutorial window.
fn show_intro(world: &World) {
    let page = dist_page("data/scripts/ai/others/Tutorial/tutorial_01.html", 0);
    crate::game_loop::helpers::send_to_client(world, 1, server_packets::tutorial_show_html(&page));
}

/// A character that has not finished the intro gets the window 26 s after
/// logging in, with the client's tutorial step 5.
#[test]
fn the_intro_window_opens_26_seconds_after_login() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    quests::notify_login(&mut world, 1, 3001);
    advance_ticks(&mut world, INTRO_TICKS - 1);
    assert!(drain(&mut rx).is_empty(), "nothing before 26 s");
    advance_ticks(&mut world, 1);
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::TUTORIAL_SHOW_HTML)
        .expect("tutorial window");
    let text: String = html[5..].chunks(2).map(|c| char::from(c[0])).collect();
    assert!(text.contains("bypass -h chat_window"), "{text}");
    assert_eq!(tutorial_show_id(&pkts), vec![5]);
}

/// The window's button (`bypass -h chat_window`, sent as a tutorial bypass
/// press) closes the window, marks the intro done and plays step 1 half a
/// second later. The next login shows nothing.
#[test]
fn the_chat_window_button_finishes_the_intro() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    show_intro(&world);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        tutorial_packet(
            cp::opcodes::REQUEST_TUTORIAL_PASS_CMD_TO_SERVER,
            "chat_window",
        ),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TUTORIAL_CLOSE_HTML)
    );
    assert_eq!(
        crate::game_loop::helpers::player_var_int(
            &world,
            3001,
            crate::scripts::ai::others::tutorial::TUTORIAL_VAR,
            0
        ),
        1
    );
    advance_ticks(&mut world, STEP_TICKS);
    let pkts = drain(&mut rx);
    assert_eq!(tutorial_show_id(&pkts), vec![1]);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND && p[1] == 2),
        "tutorial_voice_006"
    );

    quests::notify_login(&mut world, 1, 3001);
    advance_ticks(&mut world, INTRO_TICKS);
    assert!(drain(&mut rx).is_empty(), "the intro is done");
}

/// A link click (`RequestTutorialLinkHtml`) runs the handlers but fires no
/// `ON_PLAYER_BYPASS`, so the same command does not finish the intro.
#[test]
fn a_tutorial_link_click_is_not_a_bypass_event() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    show_intro(&world);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        tutorial_packet(cp::opcodes::REQUEST_TUTORIAL_LINK_HTML, "chat_window"),
    );
    advance_ticks(&mut world, STEP_TICKS);
    assert!(drain(&mut rx).is_empty());
    assert_eq!(
        crate::game_loop::helpers::player_var_int(
            &world,
            3001,
            crate::scripts::ai::others::tutorial::TUTORIAL_VAR,
            0
        ),
        0
    );

    on_packet(
        &mut world,
        1,
        tutorial_packet(cp::opcodes::REQUEST_TUTORIAL_LINK_HTML, "tutorial_close"),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TUTORIAL_CLOSE_HTML),
        "TutorialClose still runs"
    );
}

/// F21: `DisableTutorial` keeps the window away.
#[test]
fn disable_tutorial_skips_the_intro() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    world.cfg.character.disable_tutorial = true;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    quests::notify_login(&mut world, 1, 3001);
    advance_ticks(&mut world, INTRO_TICKS);
    assert!(drain(&mut rx).is_empty());
}
