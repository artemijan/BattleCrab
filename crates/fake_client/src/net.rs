//! The wire: login server, lobby, and a connection split into a reader task and
//! a writer, the way the real client talks to both servers.

use std::net::SocketAddr;
use std::time::Duration;

use commons::crypt::NewCrypt;
use commons::network::{PacketWriter, read_frame, write_frame};
use gameserver::network::cipher::Encryption;
use num_bigint_dig::BigUint;
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc;

/// Salvation.
const PROTOCOL: i32 = 140;

const STATIC_BLOWFISH_KEY: [u8; 16] = [
    0x6b, 0x60, 0xcb, 0x5b, 0x82, 0xce, 0x90, 0xb1, 0xcc, 0x2b, 0x6c, 0x55, 0x6c, 0x6c, 0x6c, 0x6c,
];

#[derive(Clone)]
pub struct Account {
    pub login: SocketAddr,
    pub server_id: u8,
    pub account: String,
    pub password: String,
}

/// A game connection before the world is entered: request and reply in turn.
pub struct Lobby {
    read: OwnedReadHalf,
    write: OwnedWriteHalf,
    decrypt: Option<Encryption>,
    encrypt: Option<Encryption>,
    /// The last `CharacterSelectionInfo`.
    pub selection: Vec<u8>,
}

/// A connection in the world. Packets arrive on `packets`; the channel closes
/// with the connection.
pub struct Link {
    write: OwnedWriteHalf,
    encrypt: Option<Encryption>,
    pub packets: mpsc::UnboundedReceiver<Vec<u8>>,
}

async fn send(
    write: &mut OwnedWriteHalf,
    cipher: &mut Option<Encryption>,
    body: &[u8],
) -> Result<(), String> {
    let mut b = body.to_vec();
    if let Some(c) = cipher {
        c.encrypt(&mut b);
    }
    write_frame(write, &b).await.map_err(|e| e.to_string())
}

impl Link {
    pub async fn send(&mut self, body: &[u8]) -> Result<(), String> {
        send(&mut self.write, &mut self.encrypt, body).await
    }
}

impl Lobby {
    /// Logs in, picks the server by its id, connects to the address the server
    /// list gives for it, and reaches the character selection.
    pub async fn open(a: &Account) -> Result<Self, String> {
        let (game, (lo1, lo2, po1, po2)) = login(a).await?;
        let stream = TcpStream::connect(game)
            .await
            .map_err(|e| format!("game server {game}: {e}"))?;
        let (mut read, mut write) = stream.into_split();
        let mut w = PacketWriter::new();
        w.write_u8(0x0E);
        w.write_i32(PROTOCOL);
        send(&mut write, &mut None, &w.into_bytes()).await?;
        let kp = read_frame(&mut read, 65535)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("no KeyPacket")?;
        if kp.len() < 14 || kp[0] != 0x2E || kp[1] != 1 {
            return Err(format!("protocol {PROTOCOL} refused: {kp:02x?}"));
        }
        // The KeyPacket says whether the server encrypts at all; the dist ships
        // `PacketEncryption = False`. Each direction rolls its own key, so the
        // two halves keep a cipher each.
        let cipher = || {
            (kp[10..14] != [0, 0, 0, 0]).then(|| {
                let mut c = Encryption::new();
                c.set_key(&Encryption::key_from_random(&kp[2..10].try_into().unwrap()));
                c.encrypt(&mut Vec::new());
                c
            })
        };
        let mut l = Self {
            read,
            write,
            decrypt: cipher(),
            encrypt: cipher(),
            selection: Vec::new(),
        };
        let mut w = PacketWriter::new();
        w.write_u8(0x2B);
        w.write_string(&a.account.to_lowercase());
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
        send(&mut self.write, &mut self.encrypt, body).await
    }

    pub async fn recv(&mut self) -> Result<Vec<u8>, String> {
        let frame =
            tokio::time::timeout(Duration::from_secs(10), read_frame(&mut self.read, 65535))
                .await
                .map_err(|_| "the server did not answer in 10 s")?;
        let mut d = frame
            .map_err(|e| e.to_string())?
            .ok_or("connection closed")?;
        if let Some(c) = &mut self.decrypt {
            c.decrypt(&mut d);
        }
        Ok(d)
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
        let (mut read, mut decrypt) = (self.read, self.decrypt);
        tokio::spawn(async move {
            while let Ok(Some(mut d)) = read_frame(&mut read, 65535).await {
                if let Some(c) = &mut decrypt {
                    c.decrypt(&mut d);
                }
                if tx.send(d).is_err() {
                    break;
                }
            }
        });
        Ok((
            Link {
                write: self.write,
                encrypt: self.encrypt,
                packets,
            },
            selected,
        ))
    }
}

fn dec_xor_pass(data: &mut [u8]) {
    let stop = data.len() - 8;
    let read = |d: &[u8], i: usize| i32::from_le_bytes(d[i..i + 4].try_into().unwrap());
    let mut ecx = read(data, stop);
    let mut pos = stop as isize - 4;
    while pos >= 4 {
        let enc = read(data, pos as usize);
        let edx = enc ^ ecx;
        data[pos as usize..pos as usize + 4].copy_from_slice(&edx.to_le_bytes());
        ecx = ecx.wrapping_sub(edx);
        pos -= 4;
    }
}

fn login_encrypt(crypt: &NewCrypt, body: &[u8]) -> Vec<u8> {
    let mut size = body.len() + 4;
    size += 8 - (size % 8);
    let mut data = body.to_vec();
    data.resize(size, 0);
    NewCrypt::append_checksum(&mut data);
    crypt.crypt(&mut data);
    data
}

fn unscramble_modulus(scrambled: &[u8]) -> BigUint {
    let mut m: Vec<u8> = scrambled.to_vec();
    for i in 0..0x40 {
        m[0x40 + i] ^= m[i];
    }
    for i in 0..4 {
        m[0x0d + i] ^= m[0x34 + i];
    }
    for i in 0..0x40 {
        m[i] ^= m[0x40 + i];
    }
    for i in 0..4 {
        m.swap(i, 0x4d + i);
    }
    BigUint::from_bytes_be(&m)
}

fn encrypt_credentials(modulus: &BigUint, user: &str, password: &str) -> [u8; 0x80] {
    let mut plain = [0u8; 0x80];
    plain[0x5E..0x5E + user.len()].copy_from_slice(user.as_bytes());
    plain[0x6C..0x6C + password.len()].copy_from_slice(password.as_bytes());
    let c = BigUint::from_bytes_be(&plain).modpow(&BigUint::from(65537u32), modulus);
    let bytes = c.to_bytes_be();
    let mut out = [0u8; 0x80];
    out[0x80 - bytes.len()..].copy_from_slice(&bytes);
    out
}

/// Returns the game server's address and (loginOk1, loginOk2, playOk1, playOk2).
async fn login(t: &Account) -> Result<(SocketAddr, (i32, i32, i32, i32)), String> {
    let e = |e: std::io::Error| e.to_string();
    let stream = TcpStream::connect(t.login)
        .await
        .map_err(|e| format!("login connect: {e}"))?;
    let (mut read, mut write) = stream.into_split();
    let mut init = read_frame(&mut read, 8192)
        .await
        .map_err(e)?
        .ok_or("no Init")?;
    NewCrypt::new(&STATIC_BLOWFISH_KEY).decrypt(&mut init);
    dec_xor_pass(&mut init);
    let modulus = unscramble_modulus(&init[9..9 + 128]);
    let key: [u8; 16] = init[9 + 128 + 16..9 + 128 + 32].try_into().unwrap();
    let crypt = NewCrypt::new(&key);

    async fn send(
        w: &mut tokio::net::tcp::OwnedWriteHalf,
        c: &NewCrypt,
        body: &[u8],
    ) -> Result<(), String> {
        write_frame(w, &login_encrypt(c, body))
            .await
            .map_err(|e| e.to_string())
    }
    async fn recv(r: &mut tokio::net::tcp::OwnedReadHalf, c: &NewCrypt) -> Result<Vec<u8>, String> {
        let mut d = read_frame(r, 8192)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("login connection closed")?;
        c.decrypt(&mut d);
        Ok(d)
    }

    let mut gg = vec![0x07u8];
    gg.extend_from_slice(&init[1..5]);
    gg.extend_from_slice(&[0u8; 16]);
    send(&mut write, &crypt, &gg).await?;
    let r = recv(&mut read, &crypt).await?;
    if r[0] != 0x0b {
        return Err(format!("GGAuth expected, got {:#x}", r[0]));
    }

    let mut body = vec![0x00u8];
    body.extend_from_slice(&encrypt_credentials(&modulus, &t.account, &t.password));
    send(&mut write, &crypt, &body).await?;
    let reply = recv(&mut read, &crypt).await?;
    if reply[0] != 0x03 {
        return Err(format!("login refused: {:02x?}", reply));
    }
    let lo1 = i32::from_le_bytes(reply[1..5].try_into().unwrap());
    let lo2 = i32::from_le_bytes(reply[5..9].try_into().unwrap());

    let mut w = PacketWriter::new();
    w.write_u8(0x05);
    w.write_i32(lo1);
    w.write_i32(lo2);
    send(&mut write, &crypt, &w.into_bytes()).await?;
    let list = recv(&mut read, &crypt).await?;
    if list[0] != 0x04 {
        return Err(format!("ServerList expected, got {:#x}", list[0]));
    }
    let game = server_address(&list, t.server_id)?;

    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i32(lo1);
    w.write_i32(lo2);
    w.write_u8(t.server_id);
    send(&mut write, &crypt, &w.into_bytes()).await?;
    let play = recv(&mut read, &crypt).await?;
    if play[0] != 0x07 {
        return Err(format!("PlayOk expected, got {:02x?}", play));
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
            let port = i32::from_le_bytes(row[5..9].try_into().unwrap());
            return Ok((ip, port as u16).into());
        }
    }
    Err(format!("server {id} is not in the server list"))
}
