//! G1 integration test: the transport handshake (`ProtocolVersion` → `KeyPacket`)
//! and what reaches the game thread.
//!
//! Spins up the real `accept_loop`, drives it with a TLS client, and checks the
//! `KeyPacket` layout, then that the client's next packet is forwarded to the
//! game thread byte-for-byte.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use commons::network::{PacketReader, PacketWriter, read_frame, write_frame};
use commons::tls::ServerKey;
use fake_client::tls;
use gameserver::game_loop::channel::GameEvent;
use network::NetEvent;
use network::connection::{NetworkConfig, accept_loop};
use tokio::net::TcpStream;

const PROTOCOL: i32 = 110;

/// The key of every server here.
fn tls_key() -> &'static ServerKey {
    static KEY: OnceLock<ServerKey> = OnceLock::new();
    KEY.get_or_init(ServerKey::generate)
}

async fn connect(addr: std::net::SocketAddr) -> tls::Stream {
    let connected = tls::connect(addr, &tls_key().fingerprint()).await;
    connected.expect("the handshake succeeds")
}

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
        tls: tls_key().acceptor(),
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

/// Opcode 0x0E, then the version.
fn protocol_version_body(version: i32) -> Vec<u8> {
    [&[0x0E][..], &version.to_le_bytes()].concat()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepts_protocol_and_sends_keypacket() {
    let (addr, net_rx) = start_server(cfg()).await;
    let mut stream = connect(addr).await;

    write_frame(&mut stream, &protocol_version_body(PROTOCOL))
        .await
        .unwrap();
    let reply = read_frame(&mut stream, 65535)
        .await
        .unwrap()
        .expect("KeyPacket");

    // Opcode, protocol ok, the server's id, classic.
    assert_eq!(reply, [0x2E, 1, 1, 0, 0, 0, 1]);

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

    let mut w = PacketWriter::new();
    w.write_u8(0x2B); // AUTH_LOGIN opcode (unhandled in G1, just forwarded)
    w.write_i32(0xCAFE);
    let plain = w.into_bytes();
    write_frame(&mut stream, &plain).await.unwrap();

    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    match ev {
        GameEvent::Net(NetEvent::Received { data, .. }) => {
            assert_eq!(data, plain);
        }
        _ => panic!("expected Received"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_wrong_protocol_and_closes() {
    let (addr, _net_rx) = start_server(cfg()).await;
    let mut stream = connect(addr).await;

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
    let mut stream = connect(addr).await;
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(ev, GameEvent::Net(NetEvent::Connected { .. })));

    let mut w = PacketWriter::new();
    w.write_u8(0x2B); // AUTH_LOGIN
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
    let _ok = connect(addr).await;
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

/// The game thread hears of a client once its handshake is through, and of no
/// other: neither a plain one, nor one that trusts another key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_tls_with_the_right_key_reaches_the_game_thread() {
    let mut network = cfg();
    network.security.enable_connection_flood_protection = false;
    let (addr, net_rx) = start_server(network).await;

    let mut plain = TcpStream::connect(addr).await.unwrap();
    write_frame(&mut plain, &protocol_version_body(PROTOCOL))
        .await
        .unwrap();
    let mut answer = Vec::new();
    let read = tokio::io::AsyncReadExt::read_to_end(&mut plain, &mut answer);
    let _ = tokio::time::timeout(Duration::from_secs(3), read)
        .await
        .expect("closed at once");
    // At most a TLS alert (type 21), never a packet.
    assert!(answer.is_empty() || answer[0] == 21, "{answer:02x?}");

    let other_key = ServerKey::generate().fingerprint();
    assert!(tls::connect(addr, &other_key).await.is_err());

    assert!(net_rx.try_recv().is_err(), "nobody was announced");
    let _client = connect(addr).await;
    let ev = net_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(ev, GameEvent::Net(NetEvent::Connected { .. })));
}

/// A client that opens a connection and says nothing holds one of its address's
/// places only until the handshake is due.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stalled_handshake_is_cut_and_frees_its_place() {
    let mut network = cfg();
    network.security.fast_connection_time = 0;
    network.security.max_connections_per_ip = 1;
    let (addr, net_rx) = start_server(network).await;

    let mut stalled = TcpStream::connect(addr).await.unwrap();
    let mut second = TcpStream::connect(addr).await.unwrap();
    assert!(
        matches!(read_frame(&mut second, 65535).await, Ok(None) | Err(_)),
        "the only place is taken"
    );

    let limit = commons::tls::HANDSHAKE_TIMEOUT + Duration::from_secs(3);
    let cut = tokio::time::timeout(limit, read_frame(&mut stalled, 65535)).await;
    assert!(matches!(cut.expect("cut"), Ok(None) | Err(_)));
    assert!(net_rx.try_recv().is_err(), "it was never announced");

    // The place is given back just after the socket closes.
    for _ in 0..100 {
        if tls::connect(addr, &tls_key().fingerprint()).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the place was never given back");
}
