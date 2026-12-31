//! M5 acceptance: `ReplyCharacters` → char counts in `ServerList`,
//! `RequestTempBan` → `account_data` + IP ban, `ChangePassword` roundtrip,
//! `PlayerTracert` → accounts columns.

mod common;

use common::{
    Client, HEXID, SimGameServer, TestServer, assert_login_fail, game_server_auth, login, login_ok,
    request_server_list, send_registration, start_server, test_config,
};
use commons::crypt::verify_password;
use commons::network::{PacketReader, PacketWriter};

const HEXID2: &str = "-0011223344556677889900aabbccddee";

async fn register_game_server(gs_addr: std::net::SocketAddr) -> SimGameServer {
    register_game_server_as(gs_addr, 1, HEXID).await
}

async fn register_game_server_as(
    gs_addr: std::net::SocketAddr,
    desired_id: u8,
    hexid: &str,
) -> SimGameServer {
    // An alternate id is fine: a dynamic one, for a new hexid.
    let auth = game_server_auth(desired_id, true, 7777, 1000);
    let (gs, resp) = send_registration(gs_addr, auth, hexid).await;
    assert_eq!(resp[0], 0x02);
    gs
}

/// A registered game server, and a client whose login created `account`.
async fn with_logged_in(account: &str, password: &str) -> (TestServer, SimGameServer, Client) {
    let server = start_server(test_config()).await;
    let gs = register_game_server(server.gs_addr).await;
    let (client, reply) = login(server.addr, account, password).await;
    assert_eq!(reply[0], 0x03, "LoginOk");
    (server, gs, client)
}

/// `ReplyCharacters`: `account` has `count` characters, none pending deletion.
fn reply_characters(account: &str, count: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x08);
    w.write_string(account);
    w.write_u8(count);
    w.write_u8(0);
    w.into_bytes()
}

/// `RequestTempBan` of `account` and the address `ip`.
fn request_temp_ban(account: &str, ip: &str, until: i64, reason: Option<&str>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x0A);
    w.write_string(account);
    w.write_string(ip);
    w.write_i64(until);
    w.write_u8(u8::from(reason.is_some()));
    if let Some(reason) = reason {
        w.write_string(reason);
    }
    w.into_bytes()
}

/// `MyChar` of the account `pwuser` changes its password. Returns what the
/// player is told.
async fn change_password(gs: &mut SimGameServer, current: &str, new: &str) -> String {
    let mut w = PacketWriter::new();
    w.write_u8(0x0B);
    for text in ["pwuser", "MyChar", current, new] {
        w.write_string(text);
    }
    gs.send(w.into_bytes()).await;
    let resp = gs.recv().await.expect("no ChangePasswordResponse");
    let mut r = PacketReader::new(&resp);
    assert_eq!(r.read_u8().unwrap(), 0x06, "ChangePasswordResponse opcode");
    assert_eq!(r.read_string().unwrap(), "MyChar");
    r.read_string().unwrap()
}

#[tokio::test]
async fn reply_characters_lands_in_server_list() {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr).await;

    // Typed in mixed case: everything after the login goes by the lowercase name.
    let (mut client, reply) = login(server.addr, "CharUser", "pw").await;
    let login_key = login_ok(&reply);

    // The LS should have asked us for characters on login (RequestCharacters).
    let req = gs.recv().await.expect("no RequestCharacters");
    let mut r = PacketReader::new(&req);
    assert_eq!(r.read_u8().unwrap(), 0x05, "RequestCharacters opcode");
    assert_eq!(r.read_string().unwrap(), "charuser");

    // Reply: 3 characters, none pending deletion.
    gs.send(reply_characters("charuser", 3)).await;
    common::wait_until("the character count arrives", async || {
        server.controller.chars_on_servers("charuser").await.0
    })
    .await;

    // RequestServerList → char count block present.
    let list = client.server_list(login_key).await;
    let count = list[1] as usize;
    // layout: 1 opcode + 1 count + 1 lastServer + count*21 + 2 (0xA4) + chars pairs
    let chars_block = 3 + count * 21 + 2;
    assert!(
        list.len() >= chars_block + 2,
        "char count block should be appended"
    );
    assert_eq!(list[chars_block], 1, "server id 1");
    assert_eq!(list[chars_block + 1], 3, "3 characters on Bartz");
}

/// With two game servers connected, the `ServerList` must wait for *both*
/// `ReplyCharacters` before it is sent — a fast first server no longer
/// short-circuits a slower second one (regression: the char map went non-empty
/// after the first reply and the wait exited early, dropping server 2's count).
#[tokio::test]
async fn server_list_waits_for_all_connected_gameservers() {
    let server = start_server(test_config()).await;
    let mut gs1 = register_game_server_as(server.gs_addr, 1, HEXID).await;
    let mut gs2 = register_game_server_as(server.gs_addr, 2, HEXID2).await;

    let (mut client, reply) = login(server.addr, "twogs", "pw").await;
    let login_key = login_ok(&reply);

    // Both servers are asked for the account's characters.
    let req1 = gs1.recv().await.expect("no RequestCharacters on gs1");
    assert_eq!(req1[0], 0x05);
    let req2 = gs2.recv().await.expect("no RequestCharacters on gs2");
    assert_eq!(req2[0], 0x05);

    // Server 1 answers immediately (3 chars); server 2 stays silent for now.
    gs1.send(reply_characters("twogs", 3)).await;
    common::wait_until("server 1's count arrives", async || {
        server
            .controller
            .chars_on_servers("twogs")
            .await
            .1
            .is_some()
    })
    .await;

    // The client asks for the server list while server 2 hasn't replied. The
    // login must wait (its 500 ms window), not send with only server 1's count.
    client.send(&request_server_list(login_key)).await;

    // Now server 2 answers (5 chars) — inside the wait window.
    gs2.send(reply_characters("twogs", 5)).await;

    let list = client.recv_server_list().await;
    let count = list[1] as usize;
    assert_eq!(count, 2, "both game servers listed");
    let chars_block = 3 + count * 21 + 2;
    // Parse the trailing (serverId, charCount) pairs order-independently.
    let mut counts = std::collections::HashMap::new();
    for i in 0..count {
        counts.insert(list[chars_block + i * 2], list[chars_block + i * 2 + 1]);
    }
    assert_eq!(counts.get(&1), Some(&3), "server 1 → 3 chars");
    assert_eq!(counts.get(&2), Some(&5), "server 2 → 5 chars (not dropped)");
}

#[tokio::test]
async fn temp_ban_writes_account_data_and_bans_ip() {
    let (server, mut gs, _c) = with_logged_in("hacker", "pw").await;

    let ban_until = commons::util::now_millis() + 3_600_000;
    let ban = request_temp_ban("hacker", "127.0.0.1", ban_until, Some("cheating"));
    gs.send(ban).await;
    // The last thing the packet does is to ban the address.
    common::wait_until("the address is banned", async || {
        server.controller.is_banned("127.0.0.1").await
    })
    .await;

    let value = common::account_data_value(&server.db, "hacker", "ban_temp").await;
    assert_eq!(value, Some(ban_until.to_string()), "ban_temp row written");

    // RequestTempBan also IP-bans the reported address (Java behavior), so a
    // new connection is refused: LoginFail(REASON_NOT_AUTHED).
    let (_c, first) = login(server.addr, "anyone", "pw").await;
    assert_login_fail(&first, 0x06, "REASON_NOT_AUTHED — IP banned by temp ban");

    // Stored on the ban list, ending when the game server said the account's
    // ban ends (Java would have banned the address for decades).
    let ban = common::only_ip_ban(&server.db).await;
    let (expires_at, banned_by) = (ban.expires_at, ban.banned_by);
    assert_eq!(
        (expires_at, banned_by.as_str()),
        (ban_until, "login_server")
    );
}

/// What a game server bans, and lifts, is in the login server's audit log.
#[tokio::test]
async fn bans_from_a_game_server_are_recorded() {
    let audit = commons::audit::testing::Recording::start("game-server-bans");
    let server = start_server(test_config()).await;
    common::insert_account(&server.db, "hacker", "x", 0).await;
    let mut gs = register_game_server(server.gs_addr).await;

    for level in [-1, 0] {
        let mut w = PacketWriter::new();
        w.write_u8(0x04); // ChangeAccessLevel
        w.write_i32(level);
        w.write_string("hacker");
        gs.send(w.into_bytes()).await;
    }
    let ban_until = commons::util::now_millis() + 3_600_000;
    gs.send(request_temp_ban("hacker", "10.0.0.9", ban_until, None))
        .await;
    // The last thing the packets do is to ban the address.
    common::wait_until("the address is banned", async || {
        server.controller.is_banned("10.0.0.9").await
    })
    .await;

    let records = audit.finish(commons::audit::Category::GmAudit);
    let events: Vec<_> = records
        .iter()
        .map(|record| record["event"].as_str().unwrap())
        .collect();
    assert_eq!(
        events.join(" "),
        "access_level access_level account_temp_ban ip_ban"
    );
    assert_eq!(records[0]["level"], -1);
    assert_eq!(records[1]["level"], 0);
    for record in &records[..3] {
        assert_eq!(record["target"], "hacker");
        assert_eq!(record["source"], "login_server");
    }
    assert_eq!(records[0]["by"], "game server 1");
    assert_eq!(records[2]["expires_at"], ban_until);
    assert_eq!(records[3]["ip"], "10.0.0.9");
}

#[tokio::test]
async fn change_password_roundtrip() {
    let (server, mut gs, _c) = with_logged_in("pwuser", "oldpass").await;
    // Drain the RequestCharacters the LS sent on login.
    let req = gs.recv().await.expect("no RequestCharacters");
    assert_eq!(req[0], 0x05);

    // GS reports the account in-game (ChangePassword requires that).
    common::report_in_game(&server, &mut gs, "pwuser").await;

    // Wrong current password → error message.
    let told = change_password(&mut gs, "wrongpass", "newpass").await;
    assert!(told.contains("doesn't match"));

    // Correct current password → success + DB updated.
    let told = change_password(&mut gs, "oldpass", "newpass").await;
    assert!(told.contains("successfully"));

    let password = common::account(&server.db, "pwuser").await.password;
    assert!(verify_password("newpass", &password.unwrap_or_default()));
}

#[tokio::test]
async fn player_tracert_updates_accounts() {
    let (server, mut gs, _c) = with_logged_in("traceuser", "pw").await;

    let mut w = PacketWriter::new();
    w.write_u8(0x07);
    let route = ["10.0.0.5", "10.0.0.1", "192.168.0.1", "10.1.1.1", "0.0.0.0"];
    w.write_string("traceuser");
    for text in route {
        w.write_string(text);
    }
    gs.send(w.into_bytes()).await;
    common::wait_until("the route is stored", async || {
        common::account(&server.db, "traceuser")
            .await
            .pc_ip
            .is_some()
    })
    .await;

    let account = common::account(&server.db, "traceuser").await;
    assert_eq!(account.pc_ip.as_deref(), Some("10.0.0.5"));
    let hops = [account.hop1, account.hop2, account.hop3, account.hop4];
    assert_eq!(
        hops.each_ref().map(Option::as_deref),
        [
            Some("10.0.0.1"),
            Some("192.168.0.1"),
            Some("10.1.1.1"),
            Some("0.0.0.0")
        ]
    );
}
