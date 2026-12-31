//! M2 acceptance (protocol side): Init → AuthGameGuard → GGAuth, plus the
//! wrong-session failure path.

mod common;

use std::time::Duration;

use common::{connect, handshake, login, start_server, start_server_with, test_config};
use fake_client::login_cipher;
use loginserver::context::Timeouts;

#[tokio::test]
async fn wrong_session_id_gets_login_fail() {
    let server = start_server(test_config()).await;

    let (mut read, mut write) = tokio::io::split(connect(server.addr).await);

    let mut init = commons::network::read_frame(&mut read, 8192)
        .await
        .unwrap()
        .expect("no Init frame");
    login_cipher::open_first_packet(&mut init);
    let session_id = i32::from_le_bytes(init[1..5].try_into().unwrap());
    let (crypt, _modulus) = login_cipher::read_init(&init);

    let mut body = vec![0x07u8];
    body.extend_from_slice(&session_id.wrapping_add(1).to_le_bytes()); // wrong id
    body.extend_from_slice(&[0u8; 16]);
    commons::network::write_frame(&mut write, &login_cipher::encrypt(&crypt, &body))
        .await
        .unwrap();

    let mut fail = commons::network::read_frame(&mut read, 8192)
        .await
        .unwrap()
        .expect("no LoginFail frame");
    crypt.decrypt(&mut fail);
    assert_eq!(fail[0], 0x01, "LoginFail opcode");
    assert_eq!(fail[1], 0x15, "REASON_ACCESS_FAILED");

    // Server closes after LoginFail (Java close(reason) semantics).
    assert!(
        commons::network::read_frame(&mut read, 8192)
            .await
            .unwrap()
            .is_none()
    );
}

/// The length alone closes the connection: nothing is read into memory.
#[tokio::test]
async fn a_packet_longer_than_any_login_is_refused() {
    use tokio::io::AsyncWriteExt;
    let server = start_server(test_config()).await;
    let mut client = handshake(server.addr).await;
    let header = 2000u16.to_le_bytes();
    client.write.write_all(&header).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(10), client.recv()).await;
    assert!(closed.expect("closed at once").is_none());
}

/// Each of these packets is answered, so without a limit one connection keeps
/// the server busy for as long as it likes.
#[tokio::test]
async fn a_client_that_sends_too_many_packets_is_closed() {
    let server = start_server(test_config()).await;
    let (mut client, reply) = login(server.addr, "player", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");

    let mut answered = 0;
    let last = loop {
        client.send(&[0x0E, 1, 0, 0, 0]).await; // RequestPIAgreementCheck
        let reply = client.recv().await.expect("an answer");
        if reply[0] == 0x01 || answered == 500 {
            break reply;
        }
        answered += 1;
    };
    assert!(answered >= 10, "a normal login has room: {answered}");
    assert_eq!(last[..2], [0x01, 0x15], "LoginFail, REASON_ACCESS_FAILED");
    assert!(client.recv().await.is_none(), "and closed");
}

/// A client that never sends its login is hung up on; one that is logged in may
/// think about the server list for longer.
#[tokio::test]
async fn a_client_that_does_not_log_in_is_closed() {
    let limit = Duration::from_secs(1);
    let timeouts = Timeouts {
        client_login: limit,
        ..Timeouts::default()
    };
    let server = start_server_with(test_config(), timeouts).await;
    let (mut player, reply) = login(server.addr, "player", "pw").await;
    assert_eq!(reply[0], 0x03, "LoginOk");

    let mut idle = handshake(server.addr).await;
    let closed = tokio::time::timeout(Duration::from_secs(10), idle.recv()).await;
    assert!(closed.expect("the idle client is closed").is_none());

    // The player connected first, so the limit is over for that connection too.
    let mut request = vec![0x05];
    request.extend_from_slice(&reply[1..9]);
    player.send(&request).await;
    let list = player.recv().await.expect("still connected");
    assert_eq!(list[0], 0x04, "ServerList opcode");
}

/// The login server's answer to a client that is no client of ours: none, and
/// the connection is closed.
#[tokio::test]
async fn only_tls_with_the_right_key_gets_in() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = start_server(test_config()).await;

    let other_key = commons::tls::ServerKey::generate().fingerprint();
    let refused = fake_client::tls::connect(server.addr, &other_key).await;
    assert!(refused.is_err(), "the client does not know this key");

    // An old client waits for `Init` and answers it.
    let mut plain = tokio::net::TcpStream::connect(server.addr).await.unwrap();
    plain.write_all(&[24, 0, 7, 0, 0, 0, 0, 0]).await.unwrap();
    let mut answer = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(3), plain.read_to_end(&mut answer));
    let _ = read.await.expect("closed at once");
    // At most a TLS alert (type 21), never a packet.
    assert!(answer.is_empty() || answer[0] == 21, "{answer:02x?}");

    let (_client, reply) = login(server.addr, "player", "pw").await;
    assert_eq!(reply[0], 0x03, "and others get in as before");
}
