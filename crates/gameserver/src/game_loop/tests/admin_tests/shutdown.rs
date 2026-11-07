//! `AdminShutdown` and `Shutdown`'s countdown: the marks, the login server
//! status, the abort and its quirks.

use super::*;
use crate::loginlink::{LoginLinkCommand, status};

type LinkRx = UnboundedReceiver<LoginLinkCommand>;

fn gm(cmd: &str, world: &mut World) {
    on_packet(world, 1, build_admin(cmd));
    // The admin command confirmation.
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

/// The `SERVER_LIST_STATUS` values pushed to the login server.
fn statuses(link: &mut LinkRx) -> Vec<i32> {
    let mut out = Vec::new();
    while let Ok(cmd) = link.try_recv() {
        if let LoginLinkCommand::ServerStatus { attrs } = cmd {
            out.extend(
                attrs
                    .iter()
                    .filter(|(k, _)| *k == status::SERVER_LIST_STATUS)
                    .map(|(_, v)| *v),
            );
        }
    }
    out
}

/// The seconds of each "The server will be shut down in $s1 sec." line.
fn quit_seconds(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE && i16::from_le_bytes([p[1], p[2]]) == 1
        })
        .map(|p| i32::from_le_bytes([p[5], p[6], p[7], p[8]]))
        .collect()
}

fn announcements(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| parse_creature_say(p).3)
        .collect()
}

fn setup() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    LinkRx,
) {
    let (mut world, _tx, _db_rx, mut link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7611, 100);
    let mut user = ingame_player_access(&mut world, 2, 7612, 0);
    drain(&mut gm_rx);
    drain(&mut user);
    statuses(&mut link);
    (world, gm_rx, user, link)
}

/// A 30 s shutdown: 30 is a mark, so the start sends nothing and the first
/// second sends it. The status goes `DOWN` at once (60 s or less), the marks
/// follow, and at zero the countdown is finished, after which an abort only
/// logs.
#[test]
fn a_shutdown_counts_the_marks_and_closes_the_server() {
    let (mut world, _gm, mut user, mut link) = setup();
    gm("server_shutdown 30", &mut world);
    assert_eq!(quit_seconds(&drain(&mut user)), [30]);
    assert_eq!(statuses(&mut link), [status::STATUS_DOWN]);
    assert_eq!(world.login.server_status, status::STATUS_DOWN);

    advance_ticks(&mut world, 310);
    assert_eq!(quit_seconds(&drain(&mut user)), [10, 5, 4, 3, 2, 1]);
    assert!(world.shutdown.finished);
    assert!(!world.shutdown.counting());

    gm("server_abort", &mut world);
    assert!(announcements(&drain(&mut user)).is_empty());
    assert!(statuses(&mut link).is_empty());
}

/// Off a mark the start sends the seconds itself. The abort reads "aborts
/// aborting" (the mode is `ABORT` by then), and the countdown stops at its
/// next second, pushing `AUTO`.
#[test]
fn an_abort_says_aborting_and_reopens_the_server() {
    let (mut world, _gm, mut user, mut link) = setup();
    gm("server_restart 100", &mut world);
    assert_eq!(quit_seconds(&drain(&mut user)), [100]);
    assert!(world.shutdown.counting());

    gm("server_abort", &mut world);
    assert_eq!(
        announcements(&drain(&mut user)),
        ["Server aborts aborting and continues normal operation!"]
    );
    advance_ticks(&mut world, 10);
    assert!(!world.shutdown.counting());
    assert_eq!(statuses(&mut link), [status::STATUS_AUTO]);
    assert!(!world.shutdown.finished);

    // `_counterInstance` stays set: a second abort announces again.
    gm("server_abort", &mut world);
    assert_eq!(announcements(&drain(&mut user)).len(), 1);
}

/// An abort after the status went `DOWN` restores it (`GM_ONLY` with
/// `ServerGMOnly`), and then the thread's tail sets `AUTO` regardless.
#[test]
fn an_abort_under_a_minute_restores_then_sets_auto() {
    let (mut world, _gm, _user, mut link) = setup();
    world.cfg.general.server_gm_only = true;
    gm("server_shutdown 60", &mut world);
    gm("server_abort", &mut world);
    advance_ticks(&mut world, 10);
    assert_eq!(
        statuses(&mut link),
        [
            status::STATUS_DOWN,
            status::STATUS_GM_ONLY,
            status::STATUS_AUTO
        ]
    );
}

/// A second countdown does not stop the first: both threads step the
/// shared seconds.
#[test]
fn a_second_countdown_runs_beside_the_first() {
    let (mut world, _gm, _user, _link) = setup();
    gm("server_shutdown 200", &mut world);
    gm("server_shutdown 200", &mut world);
    assert_eq!(world.shutdown.threads.len(), 2);
    advance_ticks(&mut world, 100);
    // 199 after both starts, then two a second.
    assert_eq!(world.shutdown.seconds, 179);
}

/// No seconds shows the form; anything but digits after the command is the
/// usage line and the form.
#[test]
fn the_form_and_the_usage_line() {
    let (mut world, mut gm_rx, _user, _link) = setup();
    gm("server_shutdown", &mut world);
    let out = drain(&mut gm_rx);
    let html = out
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the form");
    assert!(html.contains("<title>Shutdown Server</title>"));
    assert!(html.contains("<td>Players Online:</td><td>2</td>"));
    assert!(!html.contains("%time%"));
    assert!(out.iter().all(|p| system_message_text(p).is_none()));

    gm("server_restart 10 20", &mut world);
    let out = drain(&mut gm_rx);
    assert!(
        out.iter()
            .filter_map(|p| system_message_text(p))
            .any(|t| t == "Usage: //server_restart <seconds>")
    );
    assert!(out.iter().any(|p| decode_npc_html(p).is_some()));
    assert!(!world.shutdown.started);
}
