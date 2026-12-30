//! The server's life: the shutdown countdown, what the login server is told,
//! the client's route trace, the durations of schedules.

use super::*;

use network::loginlink::status;
use network::server_packets::{opcodes, sm_ids};

/// Every `SERVER_LIST_STATUS` value pushed over the login link, in order.
fn pushed_statuses(link_rx: &mut UnboundedReceiver<LoginLinkCommand>) -> Vec<i32> {
    drain_rx(link_rx)
        .into_iter()
        .filter_map(|c| match c {
            LoginLinkCommand::ServerStatus { attrs } => attrs
                .iter()
                .find(|(a, _)| *a == status::SERVER_LIST_STATUS)
                .map(|&(_, v)| v),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Shutdown
// ---------------------------------------------------------------------------

/// `Shutdown.sendServerQuit` is system message 1 with the seconds as its
/// `$s1`, at the start and at each mark; nothing more is said at 0.
#[test]
fn the_countdown_speaks_in_system_message_1_and_is_silent_at_zero() {
    let (mut world, _db, _db_rx, _link_rx) = admin_world();
    let mut rx = ingame_player(&mut world, 1, 9501, 0, 0, 0);
    drain(&mut rx);

    crate::game_loop::admin::begin_shutdown(&mut world, 12, false);
    let start: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .collect();
    assert_eq!(start.len(), 1);
    assert_eq!(
        sm_id(&start[0]),
        sm_ids::THE_SERVER_WILL_BE_COMING_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT
    );
    assert_eq!(sysmsg_int(&start[0]), Some(12));

    advance_ticks(&mut world, 125);
    let marks: Vec<i32> = drain(&mut rx)
        .iter()
        .filter_map(|p| sysmsg_int(p))
        .collect();
    assert_eq!(
        marks,
        vec![10, 5, 4, 3, 2, 1],
        "the marks, and no line at 0"
    );
}

/// With a minute or less to go the server is listed as down on the login
/// server; an abort lists it as it was (GM-only here), says so as an
/// announcement naming the mode, and does not open a GM-only server.
#[test]
fn the_last_minute_lists_the_server_down_and_an_abort_restores_it() {
    let (mut world, _db, _db_rx, mut link_rx) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9502, 100);
    world.cfg.general.server_gm_only = true;
    world.login.server_status = status::STATUS_GM_ONLY;
    drain(&mut gm_rx);
    drain_rx(&mut link_rx);

    crate::game_loop::admin::begin_shutdown(&mut world, 90, true);
    assert!(
        pushed_statuses(&mut link_rx).is_empty(),
        "90 s out: still open"
    );
    advance_ticks(&mut world, 310);
    assert_eq!(pushed_statuses(&mut link_rx), vec![status::STATUS_DOWN]);
    assert_eq!(world.login.server_status, status::STATUS_DOWN);

    drain(&mut gm_rx);
    gm(&mut world, 1, "server_abort");
    assert!(world.pending_shutdown.is_none());
    assert_eq!(
        pushed_statuses(&mut link_rx),
        vec![status::STATUS_GM_ONLY],
        "back to GM-only, not opened to everyone"
    );
    let said = drain(&mut gm_rx);
    assert!(
        said.iter().any(|p| p[0] == opcodes::SAY2
            && contains_utf16(
                p,
                "Server aborts restarting and continues normal operation!"
            )),
        "the abort is announced, naming the mode"
    );
}

/// A countdown started over a running one replaces it: the old one's beats
/// say nothing.
#[test]
fn a_replaced_countdown_does_not_keep_beating() {
    let (mut world, _db, _db_rx, _link_rx) = admin_world();
    let mut rx = ingame_player(&mut world, 1, 9503, 0, 0, 0);

    crate::game_loop::admin::begin_shutdown(&mut world, 35, false);
    advance_ticks(&mut world, 20);
    crate::game_loop::admin::begin_shutdown(&mut world, 300, false);
    drain(&mut rx);
    // The first countdown's 30 s mark would have fallen here.
    advance_ticks(&mut world, 100);
    assert_eq!(
        count_system_messages(&drain(&mut rx)),
        0,
        "no beat from the replaced countdown"
    );
}

// ---------------------------------------------------------------------------
// Login link
// ---------------------------------------------------------------------------

/// `AuthResponse`: the login server is told who is in game here.
#[test]
fn registration_reports_the_players_in_game() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 9504, 0, 0, 0);
    drain_rx(&mut link_rx);

    crate::game_loop::net::handle_login_link_event(
        &mut world,
        network::loginlink::LoginLinkEvent::Registered {
            server_id: 1,
            server_name: "Bartz".to_string(),
        },
    );
    let sent = drain_rx(&mut link_rx);
    assert!(
        sent.iter().any(
            |c| matches!(c, LoginLinkCommand::PlayerInGame { accounts } if accounts == &["bob".to_string()])
        ),
        "PlayerInGame for the account in game"
    );
}

/// `doKickPlayer` for an account that is not in game only answers
/// `PlayerLogout`; a client of that account still waiting on its auth keeps
/// waiting.
#[test]
fn a_kick_for_an_account_not_in_game_leaves_its_waiting_client() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    world.login.waiting.insert(
        "alice".to_string(),
        crate::game_loop::world::WaitingClient {
            client_id: 7,
            session_key: SessionKey::new(1, 2, 3, 4),
        },
    );
    crate::game_loop::net::handle_login_link_event(
        &mut world,
        network::loginlink::LoginLinkEvent::KickPlayer {
            account: "alice".to_string(),
        },
    );
    assert!(world.login.waiting.contains_key("alice"));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerLogout { .. }
    ));
}

/// `TimeUtil.parseDuration`: weeks, months (30 days) and years (365) count
/// at this revision; no unit, or an unknown one, is an error.
#[test]
fn durations_parse_every_unit_java_names() {
    use commons::util::parse_duration_ms;
    assert_eq!(parse_duration_ms("20secs"), Some(20_000));
    assert_eq!(parse_duration_ms("9MIN"), Some(540_000));
    assert_eq!(parse_duration_ms("2weeks"), Some(14 * 86_400_000));
    assert_eq!(parse_duration_ms("1month"), Some(30 * 86_400_000));
    assert_eq!(parse_duration_ms("1year"), Some(365 * 86_400_000));
    assert_eq!(parse_duration_ms("15"), None);
    assert_eq!(parse_duration_ms("mins"), None);
    assert_eq!(parse_duration_ms("5fortnights"), None);
}

/// `EnterWorld` → `sendClientTracert`: the five addresses the client sent,
/// the first its own, to the login server.
#[test]
fn entering_the_world_sends_the_clients_tracert() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    let (out_tx, _out_rx) = tokio::sync::mpsc::unbounded_channel();
    let bundle = Player::from_char(&world.data, &dummy_char(9507, "Tracer"));
    world.clients.insert(
        1,
        ClientSession::Entering(Box::new(get_test_session(1, out_tx, bundle))),
    );
    drain_rx(&mut link_rx);
    let mut body: Vec<u8> = (1..=20).collect();
    body.extend_from_slice(&[0; 84]);
    crate::game_loop::net::send_client_tracert(&mut world, 1, &body);
    let sent = drain_rx(&mut link_rx);
    assert!(sent.iter().any(|c| matches!(
        c,
        LoginLinkCommand::PlayerTracert { account, pc_ip, hops }
            if account == "bob" && pc_ip == "1.2.3.4" && hops[3] == "17.18.19.20"
    )));
}
