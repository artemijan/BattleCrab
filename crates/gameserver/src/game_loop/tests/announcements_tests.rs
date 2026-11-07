//! `AnnouncementsTable`: the stored rows, the login lines, the auto
//! announcements' timer and `//announces`.

use super::*;
use crate::db::AnnouncementRow;
use crate::enums::ChatType;
use crate::game_loop::social::announcements::{self as ann, AnnouncementType};

fn row(id: i32, kind: i32, content: &str) -> AnnouncementRow {
    AnnouncementRow {
        id,
        kind,
        initial: 0,
        delay: 0,
        repeat: 0,
        author: "Admin".into(),
        content: content.into(),
    }
}

fn auto_row(id: i32, content: &str, initial: i64, delay: i64, repeat: i32) -> AnnouncementRow {
    AnnouncementRow {
        initial,
        delay,
        repeat,
        ..row(id, AnnouncementType::AutoNormal.id(), content)
    }
}

/// `(chat type, name, text)` of each `CreatureSay`.
fn says(pkts: &[Vec<u8>]) -> Vec<(i32, String, String)> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| {
            let (_, chat, name, text, _) = parse_creature_say(p);
            (chat, name, text)
        })
        .collect()
}

const ANN: i32 = ChatType::Announcement as i32;
const CRIT: i32 = ChatType::CriticalAnnounce as i32;

/// The login lines: the normal rows, then the critical, then the event
/// lines in their period, each under the player's own name. A stored
/// `EVENT` row is skipped, an unknown type loads as `NORMAL`, and the auto
/// ones are not sent at login.
#[test]
fn login_sends_normal_then_critical_then_event_lines() {
    let (mut world, ..) = test_world();
    world.id_pool = 0x1000_0000..0x1000_1000;
    ann::load(
        &mut world,
        vec![
            row(1, 1, "crit one"),
            row(2, 0, "normal two"),
            row(3, 2, "stored event"),
            row(4, 9, "unknown type"),
            auto_row(5, "auto", 1000, 10_000, -1),
        ],
    );
    ann::add_event(&mut world, 100, 200, "event line").unwrap();
    ann::add_event(&mut world, 300, 400, "later event").unwrap();
    assert!(!world.announcements.entries.contains_key(&3));
    assert_eq!(world.announcements.next_id, 6);

    let lines = says(&ann::login_packets(&world, "Me", 150));
    assert_eq!(
        lines,
        [
            (ANN, "Me".into(), "normal two".into()),
            (ANN, "Me".into(), "unknown type".into()),
            (CRIT, "Me".into(), "crit one".into()),
            (ANN, "Me".into(), "event line".into()),
        ]
    );
}

/// An auto announcement: after `initial`, then every `delay`, `repeat`
/// times, each line to everyone online. A stored `repeat` of 0 never fires.
#[test]
fn auto_announcements_run_their_count() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    drain(&mut rx);
    ann::load(
        &mut world,
        vec![
            AnnouncementRow {
                kind: AnnouncementType::AutoCritical.id(),
                ..auto_row(1, "first\nsecond", 2000, 10_000, 2)
            },
            auto_row(2, "never", 1000, 10_000, 0),
        ],
    );

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(2000));
    assert_eq!(
        says(&drain(&mut rx)),
        [
            (CRIT, String::new(), "first".into()),
            (CRIT, String::new(), "second".into()),
        ]
    );
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(10_000));
    assert_eq!(says(&drain(&mut rx)).len(), 2);
    // Two runs done: nothing more.
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(30_000));
    assert!(says(&drain(&mut rx)).is_empty());
}

fn gm_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, db_rx, _l) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let rx = ingame_player_access(&mut world, 1, 7701, 100);
    (world, db_rx, rx)
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// `//announces add`: the checks in Java's order, the stored row, the
/// timer, then the list.
#[test]
fn adding_checks_stores_and_lists() {
    let (mut world, mut db_rx, mut rx) = gm_world();
    let mut other = ingame_player(&mut world, 2, 7702, 0, 0, 0);
    ann::load(&mut world, vec![row(7, 0, "old")]);
    drain(&mut rx);
    drain(&mut other);

    on_packet(&mut world, 1, build_admin("announces add"));
    assert!(board_html(&drain(&mut rx)).contains("admin_announces add $typeBox"));

    on_packet(
        &mut world,
        1,
        build_admin("announces add AUTO_NORMAL 5 x 3 hi"),
    );
    on_packet(
        &mut world,
        1,
        build_admin("announces add AUTO_NORMAL 5 9 3 hi"),
    );
    on_packet(
        &mut world,
        1,
        build_admin("announces add AUTO_NORMAL 5 10 3"),
    );
    assert_eq!(
        texts(&drain(&mut rx)),
        [
            "Syntax: //announces add <type> <delay> <repeat> <text>",
            "Delay cannot be less then 10 seconds!",
            "Syntax: //announces add <type> <delay> <repeat> <text>",
        ]
    );
    drain_db(&mut db_rx);

    on_packet(
        &mut world,
        1,
        build_admin("announces add auto_normal 5 10 0 hello there"),
    );
    let out = drain(&mut rx);
    assert!(texts(&out).contains(&"Announcement has been successfully added!".to_string()));
    let list = board_html(&out);
    assert!(
        list.contains("<td width=80>8</td><td width=100>AUTO_NORMAL</td><td width=100>P7701</td>")
    );
    assert!(list.contains("bypass -h admin_announces restart 8"));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::InsertAnnouncement { row, auto: true }
            if row.id == 8 && row.repeat == -1 && row.initial == 5000 && row.delay == 10_000
                && row.content == "hello there"
    )));

    // `repeat` 0 became -1: it runs for ever.
    for _ in 0..3 {
        advance_ticks(&mut world, crate::scheduler::ms_to_ticks(10_000));
    }
    assert!(says(&drain(&mut other)).len() >= 3);
}

/// `edit` keeps a kind within its group and does not restart the timer;
/// `restart` does. An event line cannot be edited, and the list offers it no
/// Edit button.
#[test]
fn editing_restarting_and_event_lines() {
    let (mut world, mut db_rx, mut rx) = gm_world();
    world.id_pool = 0x1000_0000..0x1000_1000;
    ann::load(
        &mut world,
        vec![row(1, 0, "plain"), auto_row(2, "tick", 1000, 10_000, 3)],
    );
    let ev = ann::add_event(&mut world, 0, i64::MAX, "event").unwrap();
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        build_admin("announces edit 1 AUTO_NORMAL 0 10 0"),
    );
    on_packet(&mut world, 1, build_admin("announces edit 2 NORMAL 0 10 0"));
    assert_eq!(
        texts(&drain(&mut rx)),
        [
            "Announce type can be changed only to NORMAL or CRITICAL!",
            "Announce type can be changed only to AUTO_NORMAL or AUTO_CRITICAL!",
        ]
    );

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    let state = |w: &World| {
        w.announcements.entries[&2]
            .auto
            .as_ref()
            .unwrap()
            .current_state
    };
    assert_eq!(state(&world), 2);
    drain_db(&mut db_rx);
    on_packet(
        &mut world,
        1,
        build_admin("announces edit 2 AUTO_CRITICAL 1 20 5 new text"),
    );
    let a = &world.announcements.entries[&2];
    assert_eq!(a.kind, AnnouncementType::AutoCritical);
    assert_eq!(a.content, "new text");
    assert_eq!(a.auto.as_ref().unwrap().delay, 20_000);
    assert_eq!(state(&world), 2, "the edit leaves the count");
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateAnnouncement { auto: true, .. }))
    );
    on_packet(&mut world, 1, build_admin("announces restart 2"));
    assert_eq!(state(&world), 5);

    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        build_admin(&format!("announces edit {ev} NORMAL 0 10 0 x")),
    );
    assert_eq!(
        texts(&drain(&mut rx)),
        vec![format!(
            "Exception during execution of  'admin_announces edit {ev} NORMAL 0 10 0 x': java.lang.UnsupportedOperationException"
        )]
    );

    // Past `int`: `isNumeric` holds, `parseInt` throws out of the handler.
    on_packet(&mut world, 1, build_admin("announces remove 99999999999"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Exception during execution of  'admin_announces remove 99999999999': java.lang.NumberFormatException: For input string: \"99999999999\"".to_string()]
    );
    assert_eq!(world.announcements.entries[&ev].content, "event");

    on_packet(&mut world, 1, build_admin("announces list"));
    let list = board_html(&drain(&mut rx));
    assert!(list.contains("<td width=100>EVENT</td><td width=100>N/A</td>"));
    assert!(!list.contains(&format!("admin_announces edit {ev}")));
    assert!(list.contains(&format!("admin_announces show {ev}")));
}

/// `remove` deletes the row and stops the timer; an unknown id is said.
#[test]
fn removing_stops_the_timer() {
    let (mut world, mut db_rx, mut rx) = gm_world();
    let mut other = ingame_player(&mut world, 2, 7702, 0, 0, 0);
    ann::load(&mut world, vec![auto_row(4, "tick", 1000, 10_000, -1)]);
    drain(&mut rx);
    drain(&mut other);

    on_packet(&mut world, 1, build_admin("announces remove 4"));
    on_packet(&mut world, 1, build_admin("announces remove 4"));
    let said = texts(&drain(&mut rx));
    assert_eq!(
        said,
        [
            "Announcement has been successfully removed!",
            "Announcement does not exist!"
        ]
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteAnnouncement { id: 4 }))
    );
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(20_000));
    assert!(says(&drain(&mut other)).is_empty());
}

/// Eight to a page, with the pager once there is a second page.
#[test]
fn the_list_pages_by_eight() {
    let (mut world, _db, mut rx) = gm_world();
    ann::load(&mut world, (1..=9).map(|i| row(i, 0, "x")).collect());
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin("announces list"));
    let first = board_html(&drain(&mut rx));
    assert!(first.contains("admin_announces show 8"));
    assert!(!first.contains("admin_announces show 9"));
    assert!(first.contains("bypass admin_announces list page=1"));
    on_packet(&mut world, 1, build_admin("announces list page=1"));
    let second = board_html(&drain(&mut rx));
    assert!(second.contains("admin_announces show 9"));
    assert!(!second.contains("admin_announces show 1\""));
}
