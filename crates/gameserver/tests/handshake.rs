//! G1 integration test: the transport handshake (`ProtocolVersion` → `KeyPacket`)
//! and a live encrypted round-trip through the connection task.
//!
//! Spins up the real `accept_loop`, drives it with a raw TCP client, and checks
//! the `KeyPacket` layout, then that a packet encrypted by the client's cipher
//! is decrypted and forwarded to the game thread byte-for-byte.

use std::sync::Arc;
use std::time::Duration;

use commons::network::{PacketReader, PacketWriter, read_frame, write_frame};
use gameserver::game_loop::channel::GameEvent;
use network::NetEvent;
use network::cipher::Encryption;
use network::connection::{NetworkConfig, accept_loop};
use tokio::net::TcpStream;

const PROTOCOL: i32 = 110;

async fn start_server(
    cfg: NetworkConfig,
) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<GameEvent>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (net_tx, net_rx) = std::sync::mpsc::channel::<GameEvent>();
    tokio::spawn(accept_loop(
        listener,
        gameserver::game_loop::channel::net_event_tx(net_tx),
        Arc::new(cfg),
        None,
    ));
    (addr, net_rx)
}

fn cfg() -> NetworkConfig {
    NetworkConfig {
        packet_encryption: true,
        protocol_list: vec![PROTOCOL],
        server_id: 1,
        is_classic: true,
        // The shipped `Security.ini` defaults, so the transport limits are
        // exercised by the end-to-end tests rather than bypassed by them.
        security: data::config::SecurityConfig::default(),
        drop_packets: false,
        drop_packet_threshold: 0,
    }
}

fn protocol_version_body(version: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x0E); // PROTOCOL_VERSION opcode
    w.write_i32(version);
    w.into_bytes()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepts_protocol_and_sends_keypacket() {
    let (addr, net_rx) = start_server(cfg()).await;
    let mut stream = TcpStream::connect(addr).await.unwrap();

    write_frame(&mut stream, &protocol_version_body(PROTOCOL))
        .await
        .unwrap();
    let reply = read_frame(&mut stream, 65535)
        .await
        .unwrap()
        .expect("KeyPacket");

    // KeyPacket is the server's first packet → sent in the clear (cipher pass-through).
    let mut r = PacketReader::new(&reply);
    assert_eq!(r.read_u8().unwrap(), 0x2E, "VERSION_CHECK opcode");
    assert_eq!(r.read_u8().unwrap(), 1, "result = protocol ok");
    let mut key8 = [0u8; 8];
    for b in &mut key8 {
        *b = r.read_u8().unwrap();
    }
    assert_eq!(r.read_i32().unwrap(), 1, "packet encryption flag");
    assert_eq!(r.read_i32().unwrap(), 1, "server id");
    assert_eq!(r.read_u8().unwrap(), 1);
    assert_eq!(r.read_i32().unwrap(), 0, "obfuscation key");
    assert_eq!(r.read_u8().unwrap(), 1, "isClassic");

    // The game thread must have been told the client connected.
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(ev, GameEvent::Net(NetEvent::Connected { .. })));
    // …and of the accepted version (`client.setProtocolVersion`).
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(
        ev,
        GameEvent::Net(NetEvent::ProtocolVersion {
            version: PROTOCOL,
            ..
        })
    ));

    // Now drive an encrypted packet the way the real client would. The client
    // encrypts its first real packet (AuthLogin) — the KeyPacket-first
    // pass-through is a server-only quirk. Model that with an enabled cipher and
    // a fresh out-key (matching the server's fresh in-key on its first decrypt).
    let key = Encryption::key_from_random(&key8);
    let mut client = Encryption::new();
    client.set_key(&key);
    client.encrypt(&mut Vec::new()); // consume the pass-through (no key shift)

    let mut w = PacketWriter::new();
    w.write_u8(0x2B); // AUTH_LOGIN opcode (unhandled in G1, just forwarded)
    w.write_i32(0xCAFE);
    let plain = w.into_bytes();
    let mut wire = plain.clone();
    client.encrypt(&mut wire);
    assert_ne!(wire, plain, "client body must be encrypted");
    write_frame(&mut stream, &wire).await.unwrap();

    // The server must decrypt it back to the original bytes and forward it.
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    match ev {
        GameEvent::Net(NetEvent::Received { data, .. }) => {
            assert_eq!(data, plain, "server decrypt must match client plaintext")
        }
        _ => panic!("expected Received"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_wrong_protocol_and_closes() {
    let (addr, _net_rx) = start_server(cfg()).await;
    let mut stream = TcpStream::connect(addr).await.unwrap();

    write_frame(&mut stream, &protocol_version_body(999))
        .await
        .unwrap();
    let reply = read_frame(&mut stream, 65535)
        .await
        .unwrap()
        .expect("KeyPacket");
    let mut r = PacketReader::new(&reply);
    assert_eq!(r.read_u8().unwrap(), 0x2E);
    assert_eq!(r.read_u8().unwrap(), 0, "result = wrong protocol");

    // Server closes after the rejection: the next read hits EOF.
    let eof = read_frame(&mut stream, 65535).await.unwrap();
    assert!(
        eof.is_none(),
        "connection should be closed after wrong protocol"
    );
}

/// Java `AuthLogin`: `if (!client.isProtocolOk()) client.closeNow()`. A client
/// that skips `ProtocolVersion` is closed, and the game thread never sees its
/// `AuthLogin`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auth_login_before_protocol_version_closes() {
    let (addr, net_rx) = start_server(cfg()).await;
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(ev, GameEvent::Net(NetEvent::Connected { .. })));

    let mut w = PacketWriter::new();
    w.write_u8(0x2B); // AUTH_LOGIN, in the clear: no key was ever handed out
    w.write_i32(0xCAFE);
    write_frame(&mut stream, &w.into_bytes()).await.unwrap();

    let eof = tokio::time::timeout(Duration::from_secs(2), read_frame(&mut stream, 65535))
        .await
        .expect("the server should close the connection");
    assert!(matches!(eof, Ok(None) | Err(_)), "closed without a reply");
    // `Disconnected` is the connection's last event, so nothing comes after it.
    loop {
        match net_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the game thread hears of the close")
        {
            GameEvent::Net(NetEvent::Disconnected { .. }) => break,
            GameEvent::Net(NetEvent::Received { .. }) => {
                panic!("the AuthLogin reached the game thread")
            }
            _ => {}
        }
    }
}

/// A banned address is closed on accept, before the game thread hears of it;
/// anyone else gets through as usual.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_banned_address_is_refused_on_accept() {
    use entities::sea_orm::ConnectionTrait;
    let ban_db = migration::testing::migrated_in_memory().await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (net_tx, net_rx) = std::sync::mpsc::channel::<GameEvent>();
    // The two connections come at once: the flood rule must not be what
    // refuses the second.
    let mut network = cfg();
    network.security.enable_connection_flood_protection = false;
    tokio::spawn(accept_loop(
        listener,
        gameserver::game_loop::channel::net_event_tx(net_tx),
        Arc::new(network),
        Some(ban_db.clone()),
    ));

    // Not banned: connected as usual.
    let _ok = TcpStream::connect(addr).await.unwrap();
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(ev, GameEvent::Net(NetEvent::Connected { .. })));

    // `127.0.0.0` covers 127.*: refused and closed.
    ban_db
        .execute_unprepared("INSERT INTO ip_bans (ip, expires_at) VALUES ('127.0.0.0', 0)")
        .await
        .unwrap();
    let mut refused = TcpStream::connect(addr).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(2), read_frame(&mut refused, 65535))
        .await
        .expect("the server should close a banned connection");
    assert!(
        matches!(closed, Ok(None) | Err(_)),
        "closed without a frame"
    );
    // `Connected` would have been sent before the close.
    assert!(
        net_rx.try_recv().is_err(),
        "the game thread never hears of it"
    );
}
