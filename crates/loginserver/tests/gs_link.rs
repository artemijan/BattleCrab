//! M4 acceptance (protocol side): a simulated Java game server registers over
//! the GS link (`InitLS` → `BlowFishKey` → `GameServerAuth` → `AuthResponse`), the
//! client sees it in `ServerList`, gets `PlayOk`, and the GS validates the
//! session via `PlayerAuthRequest` — the full end-to-end handoff.

mod common;

use commons::number::ToNumber;
use std::time::Duration;

use common::{
    Client, HEXID, SessionInts, SimGameServer, TestServer, assert_login_fail, connect_with_key,
    game_server_auth, link_with_key, login, login_ok, open_link, report_in_game, send_registration,
    session_ints, start_server, start_server_with, test_config, wait_until, with_login_key,
};
use commons::network::{PacketReader, PacketWriter};
use loginserver::context::Timeouts;
use loginserver::gs_table::hexid_from_string;

/// Registers with the stock hexid and checks what the login server calls it.
async fn register_game_server(
    gs_addr: std::net::SocketAddr,
    desired_id: u8,
    port: u16,
) -> SimGameServer {
    let auth = game_server_auth(desired_id, false, port, 5000);
    let (gs, resp) = send_registration(gs_addr, auth, HEXID).await;
    let mut r = PacketReader::new(&resp);
    assert_eq!(r.read_u8().unwrap(), 0x02, "AuthResponse opcode");
    assert_eq!(r.read_u8().unwrap(), desired_id, "assigned server id");
    assert_eq!(r.read_string().unwrap(), "Bartz");

    gs
}

/// Reports game server 1 as open to everybody, and waits until it counts.
async fn set_status_normal(server: &TestServer, gs: &mut SimGameServer) {
    let mut w = PacketWriter::new();
    w.write_u8(0x06);
    w.write_i32(1);
    w.write_i32(0x01); // SERVER_LIST_STATUS
    w.write_i32(0x02); // STATUS_NORMAL
    gs.send(w.into_bytes()).await;
    wait_until("the server is up", async || {
        let list = server.controller.server_list_data("127.0.0.1".into(), 0);
        list.await[0].up
    })
    .await;
}

/// The login server with game server 1 on port 7777, open to everybody.
async fn with_open_game_server() -> (TestServer, SimGameServer) {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;
    set_status_normal(&server, &mut gs).await;
    (server, gs)
}

/// `RequestServerLogin` for server 1 → `PlayOk`, whose session ints it returns.
async fn select_server(client: &mut Client, login_key: SessionInts) -> SessionInts {
    let mut w = with_login_key(0x02, login_key);
    w.write_u8(1);
    client.send(&w.into_bytes()).await;
    let play = client.recv().await.expect("no PlayOk");
    assert_eq!(play[0], 0x07, "PlayOk opcode");
    session_ints(&play)
}

/// The game server asks whether `key` (playOk, then loginOk) is the session of
/// `account`. Returns the verdict and the key the answer is about.
async fn validate_session(gs: &mut SimGameServer, account: &str, key: [i32; 4]) -> (u8, [i32; 4]) {
    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_string(account);
    for part in key {
        w.write_i32(part);
    }
    gs.send(w.into_bytes()).await;

    let auth = gs.recv().await.expect("no PlayerAuthResponse");
    let mut r = PacketReader::new(&auth);
    assert_eq!(r.read_u8().unwrap(), 0x03, "PlayerAuthResponse opcode");
    assert_eq!(r.read_string().unwrap(), account);
    let accepted = r.read_u8().unwrap();
    (accepted, [(); 4].map(|()| r.read_i32().unwrap()))
}

#[tokio::test]
async fn full_end_to_end_login_through_gs() {
    let (server, mut gs) = with_open_game_server().await;

    // Client logs in, in mixed case, and requests the server list.
    let (mut client, reply) = login(server.addr, "TestUser", "pw").await;
    let login_key = login_ok(&reply);

    // The LS asks the GS for character counts on login — drain it.
    let req = gs.recv().await.expect("no RequestCharacters");
    assert_eq!(req[0], 0x05, "RequestCharacters opcode");

    let list = client.server_list(login_key).await;
    assert_eq!(list[1], 1, "one server");
    let mut r = PacketReader::new(&list[3..]);
    assert_eq!(r.read_u8().unwrap(), 1, "server id");
    assert_eq!(r.read_bytes(4).unwrap(), &[127, 0, 0, 1], "resolved ip");
    assert_eq!(r.read_i32().unwrap(), 7777, "port");
    let _age = r.read_u8().unwrap();
    let _pvp = r.read_u8().unwrap();
    let _current = r.read_i16().unwrap();
    assert_eq!(r.read_i16().unwrap(), 5000, "max players");
    assert_eq!(r.read_u8().unwrap(), 0x01, "server is up");

    let [play_ok1, play_ok2] = select_server(&mut client, login_key).await;

    // The game server validates the session key with the login server. It
    // sends the account in lowercase (`AuthLogin` lowercases it), so the login
    // server must key its sessions by the lowercase name: a mixed-case login
    // once never reached character selection.
    let key = [play_ok1, play_ok2, login_key[0], login_key[1]];
    let (accepted, _) = validate_session(&mut gs, "testuser", key).await;
    assert_eq!(accepted, 1, "session accepted");
}

#[tokio::test]
async fn account_on_gs_gets_kicked_on_relogin() {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;

    report_in_game(&server, &mut gs, "dualgs").await;

    // Account exists (create via first login on another name path): create directly.
    let (_c, reply) = login(server.addr, "dualgs", "pw").await;
    // ALREADY_ON_GS → ACCOUNT_IN_USE for the client...
    assert_login_fail(&reply, 0x07, "REASON_ACCOUNT_IN_USE");

    // ...and a KickPlayer command for the game server.
    let kick = gs.recv().await.expect("no KickPlayer");
    let mut r = PacketReader::new(&kick);
    assert_eq!(r.read_u8().unwrap(), 0x04, "KickPlayer opcode");
    assert_eq!(r.read_string().unwrap(), "dualgs");
}

#[tokio::test]
async fn wrong_hexid_rejected() {
    let mut config = test_config();
    config.accept_new_gameserver = false;
    let server = start_server(config).await;

    let mut gs = link_with_key(server.gs_addr, &[0x11; 16]).await;

    // Auth with a hexid that doesn't match server 1's registration.
    let bad_hexid = hexid_from_string("1234abcd").unwrap();
    let mut w = game_server_auth(1, false, 7777, 100);
    w.write_i32(bad_hexid.len().to_i32());
    w.write_bytes(&bad_hexid);
    w.write_i32(0);
    gs.send(w.into_bytes()).await;

    let fail = gs.recv().await.expect("no LoginServerFail");
    assert_eq!(fail[0], 0x01, "LoginServerFail opcode");
    assert_eq!(fail[1], 3, "REASON_WRONG_HEXID");
}

/// The next packet is `LoginServerFail` with `NOT_AUTHED`, and then the login
/// server hangs up.
async fn assert_not_authed(gs: &mut SimGameServer, case: &str) {
    let fail = gs
        .recv()
        .await
        .unwrap_or_else(|| panic!("{case}: no answer"));
    assert_eq!(fail[..2], [0x01, 6], "{case}: LoginServerFail, NOT_AUTHED");
    assert!(gs.recv().await.is_none(), "{case}: the link is closed");
}

/// Blowfish takes 4 to 56 bytes. Any other key is an error for that link alone,
/// and its connection slot comes back: with one slot per address, the real game
/// server still gets in.
#[tokio::test]
async fn a_key_of_a_bad_length_is_refused_and_frees_the_slot() {
    let mut config = test_config();
    config.enable_flood_protection = true;
    config.fast_connection_time = 0;
    config.max_connection_per_ip = 1;
    let server = start_server(config).await;

    for len in [3, 60] {
        let mut gs = connect_with_key(server.gs_addr, &vec![0x11; len]).await;
        assert_not_authed(&mut gs, &format!("a key of {len} bytes")).await;
    }
    register_game_server(server.gs_addr, 1, 7777).await;
}

/// The sizes in `GameServerAuth` come from a peer that has proved nothing yet.
#[tokio::test]
async fn forged_sizes_in_the_registration_are_refused() {
    let server = start_server(test_config()).await;
    for (hex_size, pair_count) in [
        (-1, 0),
        (0, 0),
        (65, 0),
        (i32::MAX, 0),
        (4, -1),
        (4, i32::MAX),
    ] {
        let mut gs = link_with_key(server.gs_addr, &[0x11; 16]).await;
        let mut w = game_server_auth(1, false, 7777, 100);
        w.write_i32(hex_size);
        w.write_bytes(&vec![1; usize::try_from(hex_size.clamp(0, 65)).unwrap()]);
        w.write_i32(pair_count);
        gs.send(w.into_bytes()).await;
        assert_not_authed(
            &mut gs,
            &format!("{hex_size} hexid bytes, {pair_count} hosts"),
        )
        .await;
    }
}

/// A forged list length from a registered server ends that link in order, so
/// the server can register again.
#[tokio::test]
async fn a_forged_list_length_does_not_lock_the_server_out() {
    let server = start_server(test_config()).await;

    let mut players = PacketWriter::new();
    players.write_u8(0x02);
    players.write_i16(-1);
    let mut status = PacketWriter::new();
    status.write_u8(0x06);
    status.write_i32(i32::MAX);
    for forged in [players.into_bytes(), status.into_bytes()] {
        let mut gs = register_game_server(server.gs_addr, 1, 7777).await;
        gs.send(forged).await;
        assert!(gs.recv().await.is_none(), "the link is closed");
        wait_until("the server is unlinked", async || {
            !server.controller.status_snapshot().await[0].up
        })
        .await;
    }
    register_game_server(server.gs_addr, 1, 7777).await;
}

/// With `AcceptNewGameServer` off, the shipped setting, a server the database
/// knows still registers.
#[tokio::test]
async fn a_known_server_needs_no_accept_new_game_server() {
    let mut config = test_config();
    config.accept_new_gameserver = false;
    let server = start_server(config).await;
    register_game_server(server.gs_addr, 1, 7777).await;
}

/// Anyone can name an account at the game server, which turns them away and
/// reports a logout. The owner, on the way there, keeps the login; and the
/// answer says which session key it is about.
#[tokio::test]
async fn a_logout_does_not_undo_a_login_under_way() {
    let (server, mut gs) = with_open_game_server().await;
    let (mut client, reply) = login(server.addr, "owner", "pw").await;
    let login_key = login_ok(&reply);
    let _ = gs.recv().await; // drain RequestCharacters
    let _ = client.server_list(login_key).await;
    let [play_ok1, play_ok2] = select_server(&mut client, login_key).await;

    let mut w = PacketWriter::new();
    w.write_u8(0x03);
    w.write_string("owner");
    gs.send(w.into_bytes()).await;

    for (play_ok1, accepted) in [(play_ok1.wrapping_add(1), 0), (play_ok1, 1)] {
        let key = [play_ok1, play_ok2, login_key[0], login_key[1]];
        let answer = validate_session(&mut gs, "owner", key).await;
        assert_eq!(answer, (accepted, key));
    }
}

/// A connection to the game-server port that never registers is closed, at
/// either step of the handshake. A registered server may be silent.
#[tokio::test]
async fn a_link_that_does_not_register_is_closed() {
    let limit = Duration::from_secs(1);
    let timeouts = Timeouts {
        game_server_auth: limit,
        ..Timeouts::default()
    };
    let server = start_server_with(test_config(), timeouts).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;

    let (silent, _) = open_link(server.gs_addr).await;
    let half_way = connect_with_key(server.gs_addr, &[0x11; 16]).await;
    for (mut link, case) in [(silent, "silent"), (half_way, "half way")] {
        let closed = tokio::time::timeout(Duration::from_secs(10), link.recv()).await;
        let closed = closed.unwrap_or_else(|_| panic!("{case}: still open"));
        assert!(closed.is_none(), "{case}");
    }

    // The registered link is the oldest, so the limit is over for it too.
    let (_client, reply) = login(server.addr, "player", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");
    let request = gs.recv().await.expect("the registered server is linked");
    assert_eq!(request[0], 0x05, "RequestCharacters opcode");
}
