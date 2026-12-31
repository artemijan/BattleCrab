//! The servers' TLS against a client: what is on the wire, and what ends a
//! connection.

use commons::network::{read_frame, write_frame};
use commons::number::ToNumber;
use commons::tls::{ServerKey, ServerStream, accept};
use fake_client::tls;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A client and the server's end of a line that runs through `change`: it gets
/// each TLS record, header and all, and which end sent it.
async fn connected(
    change: impl Fn(End, &mut Vec<u8>) + Copy + Send + Sync + 'static,
) -> (tls::Stream, ServerStream) {
    let key = ServerKey::generate();
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let line = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (server_at, line_at) = (server.local_addr().unwrap(), line.local_addr().unwrap());
    tokio::spawn(async move {
        let (client, _) = line.accept().await.unwrap();
        let (from_client, to_client) = client.into_split();
        let (from_server, to_server) = TcpStream::connect(server_at).await.unwrap().into_split();
        tokio::spawn(carry(from_client, to_server, move |r| {
            change(End::Client, r);
        }));
        tokio::spawn(carry(from_server, to_client, move |r| {
            change(End::Server, r);
        }));
    });
    let acceptor = key.acceptor();
    let fingerprint = key.fingerprint();
    let (client, accepted) = tokio::join!(tls::connect(line_at, &fingerprint), async {
        accept(&acceptor, server.accept().await.unwrap().0).await
    });
    (client.unwrap(), accepted.unwrap())
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Client,
    Server,
}

async fn carry(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    change: impl Fn(&mut Vec<u8>),
) {
    let mut header = [0; 5];
    while from.read_exact(&mut header).await.is_ok() {
        let len = u16::from_be_bytes([header[3], header[4]]);
        let mut record = header.to_vec();
        record.resize(5 + usize::from(len), 0);
        from.read_exact(&mut record[5..]).await.unwrap();
        change(&mut record);
        if to.write_all(&record).await.is_err() {
            return;
        }
    }
}

/// The type byte of a record that holds data once keys are agreed on.
const APPLICATION_DATA: u8 = 23;

#[tokio::test]
async fn packets_cross_unreadable_and_in_segment_sized_records() {
    const WORD: &[u8] = b"a packet anybody could read";
    let (mut client, mut server) = connected(|_, record| {
        assert!(record.len() <= 1448, "a record of {} bytes", record.len());
        assert!(!record.windows(WORD.len()).any(|w| w == WORD));
    })
    .await;

    write_frame(&mut client, WORD).await.unwrap();
    let got = read_frame(&mut server, 65_533).await.unwrap().unwrap();
    assert_eq!(got, WORD);

    let burst: Vec<Vec<u8>> = (1..6).map(|n| vec![n; 12_345]).collect();
    let sent = burst.clone();
    let sending = tokio::spawn(async move {
        for packet in &sent {
            write_frame(&mut server, packet).await.unwrap();
        }
        server.shutdown().await.unwrap();
    });
    for packet in burst {
        let got = read_frame(&mut client, 65_533).await.unwrap().unwrap();
        assert!(got == packet, "packet {} arrives whole", packet[0]);
    }
    sending.await.unwrap();
    assert!(read_frame(&mut client, 65_533).await.unwrap().is_none());
}

#[tokio::test]
async fn a_changed_byte_ends_the_connection() {
    // The handshake's records are smaller than this packet's.
    const PACKET: [u8; 900] = [7; 900];
    for sender in [End::Client, End::Server] {
        let (mut client, mut server) = connected(|end, record| {
            let at = record.len() / 2;
            if record[0] == APPLICATION_DATA && record.len() > PACKET.len() {
                record[at] ^= u8::from(end == End::Client) | u8::from(end == End::Server) << 1;
            }
        })
        .await;
        let got = if sender == End::Client {
            write_frame(&mut client, &PACKET).await.unwrap();
            read_frame(&mut server, 65_533).await
        } else {
            write_frame(&mut server, &PACKET).await.unwrap();
            read_frame(&mut client, 65_533).await
        };
        assert!(got.is_err(), "the packet is not let through");
    }
}

/// A `ClientHello` that offers TLS 1.2 and nothing newer.
#[tokio::test]
async fn an_older_tls_version_is_refused() {
    let mut hello = vec![3, 3];
    hello.extend([9; 32]); // random
    hello.extend([0, 0, 2, 0xC0, 0x2B, 1, 0]); // no session, one cipher, no compression
    let extensions = [
        0, 10, 0, 4, 0, 2, 0, 29, // groups: X25519
        0, 13, 0, 4, 0, 2, 8, 7, // signatures: Ed25519
    ];
    hello.extend([0, extensions.len().to_u8()]);
    hello.extend(extensions);
    let mut record = vec![
        22,
        3,
        1,
        0,
        hello.len().to_u8() + 4,
        1,
        0,
        0,
        hello.len().to_u8(),
    ];
    record.extend(hello);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    client.write_all(&record).await.unwrap();
    let served = accept(
        &ServerKey::generate().acceptor(),
        listener.accept().await.unwrap().0,
    )
    .await;
    assert!(served.is_err());
    drop(served);
    let mut answer = Vec::new();
    client.read_to_end(&mut answer).await.unwrap();
    assert_eq!(answer, [21, 3, 3, 0, 2, 2, 70], "alert: protocol_version");
}
