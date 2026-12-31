//! The wire: login server, lobby, and a connection split into a reader task and
//! a writer, the way the real client talks to both servers.

use commons::number::ToNumber;
use std::net::SocketAddr;
use std::time::Duration;

use commons::network::{PacketWriter, read_frame, write_frame};
use fake_client::{auth_login, tls};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::sync::mpsc;

type Reader = ReadHalf<tls::Stream>;
type Writer = WriteHalf<tls::Stream>;

/// Salvation.
const PROTOCOL: i32 = 140;

#[derive(Clone)]
pub struct Account {
    pub login: SocketAddr,
    /// The fingerprint of the servers' key.
    pub server_key: String,
    pub server_id: u8,
    /// The account's login.
    pub name: String,
    pub password: String,
}

/// A game connection before the world is entered: request and reply in turn.
pub struct Lobby {
    read: Reader,
    write: Writer,
    /// The last `CharacterSelectionInfo`.
    pub selection: Vec<u8>,
}

/// A connection in the world. Packets arrive on `packets`; the channel closes
/// with the connection.
pub struct Link {
    write: Writer,
    pub packets: mpsc::UnboundedReceiver<Vec<u8>>,
}

async fn send(write: &mut Writer, body: &[u8]) -> Result<(), String> {
    write_frame(write, body).await.map_err(|e| e.to_string())
}

impl Link {
    pub async fn send(&mut self, body: &[u8]) -> Result<(), String> {
        send(&mut self.write, body).await
    }
}

impl Lobby {
    /// Logs in, picks the server by its id, connects to the address the server
    /// list gives for it, and reaches the character selection.
    pub async fn open(a: &Account) -> Result<Self, String> {
        let (game, (lo1, lo2, po1, po2)) = login(a).await?;
        let stream = tls::connect(game, &a.server_key)
            .await
            .map_err(|e| format!("game server {game}: {e}"))?;
        let (mut read, mut write) = tokio::io::split(stream);
        let mut w = PacketWriter::new();
        w.write_u8(0x0E);
        w.write_i32(PROTOCOL);
        send(&mut write, &w.into_bytes()).await?;
        let kp = read_frame(&mut read, 65535)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("no KeyPacket")?;
        if kp.len() < 2 || kp[0] != 0x2E || kp[1] != 1 {
            return Err(format!("protocol {PROTOCOL} refused: {kp:02x?}"));
        }
        let mut l = Self {
            read,
            write,
            selection: Vec::new(),
        };
        let mut w = PacketWriter::new();
        w.write_u8(0x2B);
        w.write_string(&a.name.to_lowercase());
        w.write_i32(po2);
        w.write_i32(po1);
        w.write_i32(lo1);
        w.write_i32(lo2);
        l.send(&w.into_bytes()).await?;
        l.expect(0x0A, "LoginResult").await?;
        l.selection = l.expect(0x09, "CharacterSelectionInfo").await?;
        Ok(l)
    }

    pub async fn send(&mut self, body: &[u8]) -> Result<(), String> {
        send(&mut self.write, body).await
    }

    pub async fn recv(&mut self) -> Result<Vec<u8>, String> {
        let frame =
            tokio::time::timeout(Duration::from_secs(10), read_frame(&mut self.read, 65535))
                .await
                .map_err(|_| "the server did not answer in 10 s")?;
        frame
            .map_err(|e| e.to_string())?
            .ok_or("connection closed".to_string())
    }

    async fn expect(&mut self, op: u8, what: &str) -> Result<Vec<u8>, String> {
        let p = self.recv().await?;
        if p.first() != Some(&op) {
            return Err(format!(
                "{what} expected, got {:02x?}",
                &p[..p.len().min(16)]
            ));
        }
        Ok(p)
    }

    pub fn characters(&self) -> i32 {
        i32::from_le_bytes(self.selection[1..5].try_into().unwrap())
    }

    pub async fn create(
        &mut self,
        name: &str,
        race: i32,
        female: bool,
        class: i32,
    ) -> Result<(), String> {
        let mut w = PacketWriter::new();
        w.write_u8(0x0C);
        w.write_string(name);
        w.write_i32(race);
        w.write_i32(i32::from(female));
        w.write_i32(class);
        // Six base stats, hair style, hair colour, face.
        for _ in 0..9 {
            w.write_i32(0);
        }
        self.send(&w.into_bytes()).await?;
        self.expect(0x0F, "CharCreateOk").await.map(|_| ())
    }

    /// Selects a character and enters the world. Returns the link and the
    /// `CharacterSelected` body.
    pub async fn enter(mut self, slot: i32) -> Result<(Link, Vec<u8>), String> {
        let mut w = PacketWriter::new();
        w.write_u8(0x12);
        w.write_i32(slot);
        w.write_i16(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        self.send(&w.into_bytes()).await?;
        let selected = self.expect(0x0B, "CharacterSelected").await?;
        // RequestKeyMapping, then EnterWorld with its trace-route body, which
        // Java refuses when short.
        self.send(&[0xD0, 0x21, 0x00]).await?;
        let mut enter = vec![0x11u8];
        enter.extend_from_slice(&[0u8; 104]);
        self.send(&enter).await?;

        let (tx, packets) = mpsc::unbounded_channel();
        let mut read = self.read;
        tokio::spawn(async move {
            while let Ok(Some(d)) = read_frame(&mut read, 65535).await {
                if tx.send(d).is_err() {
                    break;
                }
            }
        });
        Ok((
            Link {
                write: self.write,
                packets,
            },
            selected,
        ))
    }
}

/// Returns the game server's address and (loginOk1, loginOk2, playOk1, playOk2).
async fn login(t: &Account) -> Result<(SocketAddr, (i32, i32, i32, i32)), String> {
    async fn recv(r: &mut Reader) -> Result<Vec<u8>, String> {
        let frame = read_frame(r, 8192).await.map_err(|e| e.to_string())?;
        frame.ok_or("login connection closed".to_string())
    }

    let stream = tls::connect(t.login, &t.server_key)
        .await
        .map_err(|e| format!("login connect: {e}"))?;
    let (mut read, mut write) = tokio::io::split(stream);
    send(&mut write, &auth_login(&t.name, &t.password)).await?;
    let reply = recv(&mut read).await?;
    if reply[0] != 0x03 {
        return Err(format!("login refused: {reply:02x?}"));
    }
    let lo1 = i32::from_le_bytes(reply[1..5].try_into().unwrap());
    let lo2 = i32::from_le_bytes(reply[5..9].try_into().unwrap());

    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_i32(lo1);
    w.write_i32(lo2);
    send(&mut write, &w.into_bytes()).await?;
    let list = recv(&mut read).await?;
    if list[0] != 0x04 {
        return Err(format!("ServerList expected, got {:#x}", list[0]));
    }
    let game = server_address(&list, t.server_id)?;

    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i32(lo1);
    w.write_i32(lo2);
    w.write_u8(t.server_id);
    send(&mut write, &w.into_bytes()).await?;
    let play = recv(&mut read).await?;
    if play[0] != 0x07 {
        return Err(format!("PlayOk expected, got {play:02x?}"));
    }
    Ok((
        game,
        (
            lo1,
            lo2,
            i32::from_le_bytes(play[1..5].try_into().unwrap()),
            i32::from_le_bytes(play[5..9].try_into().unwrap()),
        ),
    ))
}

/// The address the server list gives for a server: count, last server, then 21
/// bytes a server (id, ip, port, age, pvp, online, max, up, type, brackets).
fn server_address(list: &[u8], id: u8) -> Result<SocketAddr, String> {
    let count = usize::from(list[1]);
    let rows = &list[3..];
    for row in rows.as_chunks::<21>().0.iter().take(count) {
        if row[0] == id {
            let ip: [u8; 4] = row[1..5].try_into().unwrap();
            let port = u32::from_le_bytes(row[5..9].try_into().unwrap());
            return Ok((ip, port.to_u16()).into());
        }
    }
    Err(format!("server {id} is not in the server list"))
}
