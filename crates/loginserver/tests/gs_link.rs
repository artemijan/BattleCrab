//! M4 acceptance (protocol side): a simulated Java game server registers over
//! the GS link (InitLS → BlowFishKey → GameServerAuth → AuthResponse), the
//! client sees it in ServerList, gets PlayOk, and the GS validates the
//! session via PlayerAuthRequest — the full end-to-end handoff.

mod common;

use std::time::Duration;

use common::{
    HandshakedClient, TestServer, login, start_server, start_server_with, test_config,
    wait_for_player_in_game, wait_until,
};
use commons::crypt::NewCrypt;
use commons::network::{PacketReader, PacketWriter, read_frame, write_frame};
use loginserver::context::Timeouts;
use loginserver::gs_link::packets::{GS_STATIC_BLOWFISH_KEY, gs_decrypt, gs_encrypt};
use loginserver::gs_table::hexid_from_string;
use num_bigint_dig::BigUint;
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

/// The stock hexid seeded in the test `gameservers` table (same as dist).
const HEXID: &str = "-2ad66b3f483c22be097019f55c8abdf0";

struct SimGameServer {
    read: OwnedReadHalf,
    write: OwnedWriteHalf,
    crypt: NewCrypt,
}

impl SimGameServer {
    async fn send(&mut self, body: Vec<u8>) {
        let data = gs_encrypt(&self.crypt, body);
        write_frame(&mut self.write, &data).await.unwrap();
    }

    async fn recv(&mut self) -> Option<Vec<u8>> {
        let mut data = read_frame(&mut self.read, 65533).await.unwrap()?;
        assert!(gs_decrypt(&self.crypt, &mut data), "GS-link checksum");
        Some(data)
    }
}

/// Connects and reads `InitLS`: the link and the login server's RSA modulus. A
/// connection hung up on at once is tried again, since the login server gives a
/// closed link's slot back just after it closes the socket.
async fn open_link(gs_addr: std::net::SocketAddr) -> (SimGameServer, BigUint) {
    for _ in 0..200 {
        let (read, write) = TcpStream::connect(gs_addr).await.unwrap().into_split();
        let mut gs = SimGameServer {
            read,
            write,
            crypt: NewCrypt::new(GS_STATIC_BLOWFISH_KEY),
        };
        let Some(init) = gs.recv().await else {
            tokio::time::sleep(Duration::from_millis(25)).await;
            continue;
        };
        // Protocol rev + RSA modulus (BigInteger.toByteArray()).
        let mut r = PacketReader::new(&init);
        assert_eq!(r.read_u8().unwrap(), 0x00, "InitLS opcode");
        assert_eq!(r.read_i32().unwrap(), 0x0106, "protocol rev");
        let key_len = r.read_i32().unwrap() as usize;
        let modulus = BigUint::from_bytes_be(r.read_bytes(key_len).unwrap());
        return (gs, modulus);
    }
    panic!("no InitLS: the login server refuses every connection");
}

/// Connect + key exchange + GameServerAuth, exactly like `LoginServerThread`.
async fn register_game_server(
    gs_addr: std::net::SocketAddr,
    desired_id: u8,
    port: u16,
) -> SimGameServer {
    let (mut gs, modulus) = open_link(gs_addr).await;

    // BlowFishKey: RSA-encrypt a fresh 16-byte key into a 64-byte block.
    let mut new_key = [0u8; 16];
    new_key[0] = 0x42;
    for (i, b) in new_key.iter_mut().enumerate().skip(1) {
        *b = (i as u8).wrapping_mul(29).wrapping_add(3);
    }
    let mut plain = [0u8; 64];
    plain[48..].copy_from_slice(&new_key);
    let c = BigUint::from_bytes_be(&plain).modpow(&BigUint::from(65537u32), &modulus);
    let mut block = vec![0u8; 64];
    let cb = c.to_bytes_be();
    block[64 - cb.len()..].copy_from_slice(&cb);

    let mut w = PacketWriter::new();
    w.write_u8(0x00);
    w.write_i32(block.len() as i32);
    w.write_bytes(&block);
    gs.send(w.into_bytes()).await;
    gs.crypt = NewCrypt::new(&new_key);

    // GameServerAuth (AuthRequest sender layout).
    let hexid = hexid_from_string(HEXID).unwrap();
    let mut w = PacketWriter::new();
    w.write_u8(0x01);
    w.write_u8(desired_id);
    w.write_u8(0); // acceptAlternate
    w.write_u8(0); // reserveHost
    w.write_i16(port as i16);
    w.write_i32(5000); // maxPlayers
    w.write_i32(hexid.len() as i32);
    w.write_bytes(&hexid);
    w.write_i32(1); // subnet/host pair count
    w.write_string("0.0.0.0/0");
    w.write_string("127.0.0.1");
    gs.send(w.into_bytes()).await;

    // AuthResponse.
    let resp = gs.recv().await.expect("no AuthResponse");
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

/// Server list, then server 1 → `PlayOk`. Returns the session key, the loginOk
/// pair (from `login_ok`, the `LoginOk` packet) first.
async fn select_server(client: &mut HandshakedClient, login_ok: &[u8]) -> [i32; 4] {
    let login_ok1 = i32::from_le_bytes(login_ok[1..5].try_into().unwrap());
    let login_ok2 = i32::from_le_bytes(login_ok[5..9].try_into().unwrap());
    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    client.send(&w.into_bytes()).await;
    let _ = client.recv().await.expect("no ServerList");

    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    w.write_u8(1);
    client.send(&w.into_bytes()).await;
    let play = client.recv().await.expect("no PlayOk");
    assert_eq!(play[0], 0x07, "PlayOk");
    let play_ok1 = i32::from_le_bytes(play[1..5].try_into().unwrap());
    let play_ok2 = i32::from_le_bytes(play[5..9].try_into().unwrap());
    [login_ok1, login_ok2, play_ok1, play_ok2]
}

#[tokio::test]
async fn full_end_to_end_login_through_gs() {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;
    set_status_normal(&server, &mut gs).await;

    // Client logs in and requests the server list.
    let (mut client, reply) = login(server.addr, "player1", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");
    let login_ok1 = i32::from_le_bytes(reply[1..5].try_into().unwrap());
    let login_ok2 = i32::from_le_bytes(reply[5..9].try_into().unwrap());

    // The LS asks the GS for character counts on login — drain it.
    let req = gs.recv().await.expect("no RequestCharacters");
    assert_eq!(req[0], 0x05, "RequestCharacters opcode");

    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    client.send(&w.into_bytes()).await;

    let list = client.recv().await.expect("no ServerList");
    assert_eq!(list[0], 0x04, "ServerList opcode");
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

    // RequestServerLogin → PlayOk.
    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    w.write_u8(1);
    client.send(&w.into_bytes()).await;

    let play = client.recv().await.expect("no PlayOk");
    assert_eq!(play[0], 0x07, "PlayOk opcode");
    let play_ok1 = i32::from_le_bytes(play[1..5].try_into().unwrap());
    let play_ok2 = i32::from_le_bytes(play[5..9].try_into().unwrap());

    // The game server validates the session key with the login server.
    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_string("player1");
    w.write_i32(play_ok1);
    w.write_i32(play_ok2);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    gs.send(w.into_bytes()).await;

    let auth = gs.recv().await.expect("no PlayerAuthResponse");
    let mut r = PacketReader::new(&auth);
    assert_eq!(r.read_u8().unwrap(), 0x03, "PlayerAuthResponse opcode");
    assert_eq!(r.read_string().unwrap(), "player1");
    assert_eq!(r.read_u8().unwrap(), 1, "session accepted");
}

#[tokio::test]
async fn mixed_case_account_authenticates_at_game_server() {
    // Regression: the game server lowercases the account in AuthLogin, so the
    // login server must key authed sessions by the lowercase name — otherwise a
    // mixed-case login never reaches character selection.
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;
    set_status_normal(&server, &mut gs).await;

    // Log in with a mixed-case username.
    let (mut client, reply) = login(server.addr, "TestUser", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");
    let _ = gs.recv().await; // drain RequestCharacters
    let [login_ok1, login_ok2, play_ok1, play_ok2] = select_server(&mut client, &reply).await;

    // The game server sends the account LOWERCASE (as it lowercases AuthLogin).
    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_string("testuser");
    w.write_i32(play_ok1);
    w.write_i32(play_ok2);
    w.write_i32(login_ok1);
    w.write_i32(login_ok2);
    gs.send(w.into_bytes()).await;

    let auth = gs.recv().await.expect("no PlayerAuthResponse");
    let mut r = PacketReader::new(&auth);
    assert_eq!(r.read_u8().unwrap(), 0x03, "PlayerAuthResponse opcode");
    assert_eq!(r.read_string().unwrap(), "testuser");
    assert_eq!(
        r.read_u8().unwrap(),
        1,
        "session accepted despite mixed-case login"
    );
}

#[tokio::test]
async fn wrong_session_key_rejected_by_player_auth() {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;

    let (_client, reply) = login(server.addr, "player2", "pw").await;
    assert_eq!(reply[0], 0x03);

    // Drain the RequestCharacters triggered by the login.
    let req = gs.recv().await.expect("no RequestCharacters");
    assert_eq!(req[0], 0x05, "RequestCharacters opcode");

    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_string("player2");
    w.write_i32(111);
    w.write_i32(222);
    w.write_i32(333);
    w.write_i32(444);
    gs.send(w.into_bytes()).await;

    let auth = gs.recv().await.expect("no PlayerAuthResponse");
    let mut r = PacketReader::new(&auth);
    assert_eq!(r.read_u8().unwrap(), 0x03);
    assert_eq!(r.read_string().unwrap(), "player2");
    assert_eq!(r.read_u8().unwrap(), 0, "session rejected");
}

#[tokio::test]
async fn account_on_gs_gets_kicked_on_relogin() {
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;

    // GS reports the account as in-game (PlayerInGame).
    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i16(1);
    w.write_string("dualgs");
    gs.send(w.into_bytes()).await;
    wait_for_player_in_game(&server).await;

    // Account exists (create via first login on another name path): create directly.
    let (_c, reply) = login(server.addr, "dualgs", "pw").await;
    // ALREADY_ON_GS → ACCOUNT_IN_USE for the client...
    assert_eq!(reply[0], 0x01, "LoginFail opcode");
    assert_eq!(reply[1], 0x07, "REASON_ACCOUNT_IN_USE");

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

    let stream = TcpStream::connect(server.gs_addr).await.unwrap();
    let (read, write) = stream.into_split();
    let mut gs = SimGameServer {
        read,
        write,
        crypt: NewCrypt::new(GS_STATIC_BLOWFISH_KEY),
    };

    let init = gs.recv().await.expect("no InitLS");
    let mut r = PacketReader::new(&init);
    r.read_u8();
    r.read_i32();
    let key_len = r.read_i32().unwrap() as usize;
    let modulus = BigUint::from_bytes_be(r.read_bytes(key_len).unwrap());

    let new_key = [0x11u8; 16];
    let mut plain = [0u8; 64];
    plain[48..].copy_from_slice(&new_key);
    let c = BigUint::from_bytes_be(&plain).modpow(&BigUint::from(65537u32), &modulus);
    let mut block = vec![0u8; 64];
    let cb = c.to_bytes_be();
    block[64 - cb.len()..].copy_from_slice(&cb);
    let mut w = PacketWriter::new();
    w.write_u8(0x00);
    w.write_i32(block.len() as i32);
    w.write_bytes(&block);
    gs.send(w.into_bytes()).await;
    gs.crypt = NewCrypt::new(&new_key);

    // Auth with a hexid that doesn't match server 1's registration.
    let bad_hexid = hexid_from_string("1234abcd").unwrap();
    let mut w = PacketWriter::new();
    w.write_u8(0x01);
    w.write_u8(1);
    w.write_u8(0);
    w.write_u8(0);
    w.write_i16(7777);
    w.write_i32(100);
    w.write_i32(bad_hexid.len() as i32);
    w.write_bytes(&bad_hexid);
    w.write_i32(0);
    gs.send(w.into_bytes()).await;

    let fail = gs.recv().await.expect("no LoginServerFail");
    assert_eq!(fail[0], 0x01, "LoginServerFail opcode");
    assert_eq!(fail[1], 3, "REASON_WRONG_HEXID");
}

/// Connect and send `key` as the session Blowfish key, the first half of the
/// handshake. The link still uses the static key afterwards.
async fn connect_with_key(gs_addr: std::net::SocketAddr, key: &[u8]) -> SimGameServer {
    let (mut gs, modulus) = open_link(gs_addr).await;

    let c = BigUint::from_bytes_be(key).modpow(&BigUint::from(65537u32), &modulus);
    let cb = c.to_bytes_be();
    let mut block = vec![0u8; 64];
    block[64 - cb.len()..].copy_from_slice(&cb);
    let mut w = PacketWriter::new();
    w.write_u8(0x00);
    w.write_i32(block.len() as i32);
    w.write_bytes(&block);
    gs.send(w.into_bytes()).await;
    gs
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
    let key = [0x11u8; 16];
    for (hex_size, pair_count) in [
        (-1, 0),
        (0, 0),
        (65, 0),
        (i32::MAX, 0),
        (4, -1),
        (4, i32::MAX),
    ] {
        let mut gs = connect_with_key(server.gs_addr, &key).await;
        gs.crypt = NewCrypt::new(&key);
        let mut w = PacketWriter::new();
        w.write_u8(0x01);
        w.write_u8(1);
        w.write_u8(0);
        w.write_u8(0);
        w.write_i16(7777);
        w.write_i32(100);
        w.write_i32(hex_size);
        w.write_bytes(&vec![1; hex_size.clamp(0, 65) as usize]);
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
    let server = start_server(test_config()).await;
    let mut gs = register_game_server(server.gs_addr, 1, 7777).await;
    set_status_normal(&server, &mut gs).await;
    let (mut client, reply) = login(server.addr, "owner", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");
    let _ = gs.recv().await; // drain RequestCharacters
    let [login_ok1, login_ok2, play_ok1, play_ok2] = select_server(&mut client, &reply).await;

    let mut w = PacketWriter::new();
    w.write_u8(0x03);
    w.write_string("owner");
    gs.send(w.into_bytes()).await;

    for (play_ok1, accepted) in [(play_ok1.wrapping_add(1), 0), (play_ok1, 1)] {
        let key = [play_ok1, play_ok2, login_ok1, login_ok2];
        let mut w = PacketWriter::new();
        w.write_u8(0x05);
        w.write_string("owner");
        for part in key {
            w.write_i32(part);
        }
        gs.send(w.into_bytes()).await;

        let auth = gs.recv().await.expect("no PlayerAuthResponse");
        let mut r = PacketReader::new(&auth);
        assert_eq!(r.read_u8().unwrap(), 0x03, "PlayerAuthResponse opcode");
        assert_eq!(r.read_string().unwrap(), "owner");
        assert_eq!(r.read_u8().unwrap(), accepted);
        assert_eq!([(); 4].map(|()| r.read_i32().unwrap()), key);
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

    let stream = TcpStream::connect(server.gs_addr).await.unwrap();
    let (read, write) = stream.into_split();
    let mut silent = SimGameServer {
        read,
        write,
        crypt: NewCrypt::new(GS_STATIC_BLOWFISH_KEY),
    };
    let init = silent.recv().await.expect("no InitLS");
    assert_eq!(init[0], 0x00, "InitLS opcode");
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
