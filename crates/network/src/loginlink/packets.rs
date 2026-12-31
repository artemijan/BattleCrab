//! GS↔LS link packets from the **game server side**: builders for
//! `loginserverpackets/game/*` (GS→LS) and parsers for
//! `loginserverpackets/login/*` (LS→GS). Payload crypto is
//! `commons::crypt::gs_link`.

use commons::crypt::RsaPublicModulus;
use commons::network::{
    Field::{self, I32, I64, Str, U8},
    Opcode, PacketReader,
};

use super::SessionKey;

// ---- GS → LS (builders) ----

/// `BlowFishKey` (0x00): the session Blowfish key, RSA-`nopadding`-encrypted
/// with the LS modulus from `InitLS`.
#[must_use]
pub fn blowfish_key(blowfish_key: &[u8], modulus: &RsaPublicModulus) -> Vec<u8> {
    let encrypted = modulus.encrypt_raw(blowfish_key);
    let mut w = 0x00_u8.writer();
    w.write_i32(encrypted.len() as i32);
    w.write_bytes(&encrypted);
    w.into_bytes()
}

/// `AuthRequest` (0x01).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn auth_request(
    id: i32,
    accept_alternate: bool,
    reserve_host: bool,
    port: u16,
    max_players: i32,
    hexid: &[u8],
    hosts: &[(String, String)], // (subnet, host)
) -> Vec<u8> {
    let mut w = 0x01_u8.writer();
    w.write_u8(id.cast_unsigned() as u8);
    w.write_u8(u8::from(accept_alternate));
    w.write_u8(u8::from(reserve_host));
    w.write_i16(port as i16);
    w.write_i32(max_players);
    w.write_i32(hexid.len() as i32);
    w.write_bytes(hexid);
    w.write_i32(hosts.len() as i32);
    for (subnet, host) in hosts {
        w.write_string(subnet);
        w.write_string(host);
    }
    w.into_bytes()
}

/// `PlayerTracert` (0x07): the client's address and the four hops before it,
/// as `EnterWorld` read them, for the login server's account row.
#[must_use]
pub fn player_tracert(account: &str, pc_ip: &str, hops: &[String; 4]) -> Vec<u8> {
    let mut w = 0x07_u8.writer();
    w.write_string(account);
    w.write_string(pc_ip);
    for hop in hops {
        w.write_string(hop);
    }
    w.into_bytes()
}

/// A list with a byte for its count, behind the `head` fields.
fn counted<'a>(
    opcode: u8,
    head: [Field<'a>; 2],
    rows: impl ExactSizeIterator<Item = Field<'a>>,
) -> Vec<u8> {
    let mut fields = head.to_vec();
    fields.push(U8(rows.len() as u8));
    fields.extend(rows);
    opcode.packet(&fields)
}

/// `SendMail` (0x09): the account, the mail template id and its arguments
/// (a byte count, then each string).
#[must_use]
pub fn send_mail(account: &str, mail_id: &str, args: &[String]) -> Vec<u8> {
    let args = args.iter().map(|a| Str(a));
    counted(0x09, [Str(account), Str(mail_id)], args)
}

/// `TempBan` (0x0A): account, IP, the ban's end in epoch milliseconds, and
/// no reason (`writeByte(0x00)`).
#[must_use]
pub fn temp_ban(account: &str, ip: &str, until_millis: i64) -> Vec<u8> {
    0x0A_u8.packet(&[Str(account), Str(ip), I64(until_millis), U8(0x00)])
}

/// `ChangePassword` (0x0B): account, character, old and new password.
#[must_use]
pub fn change_password(account: &str, character: &str, old: &str, new: &str) -> Vec<u8> {
    0x0B_u8.packet(&[Str(account), Str(character), Str(old), Str(new)])
}

/// `PlayerInGame` (0x02).
#[must_use]
pub fn player_in_game(accounts: &[String]) -> Vec<u8> {
    let mut w = 0x02_u8.writer();
    w.write_i16(accounts.len() as i16);
    for a in accounts {
        w.write_string(a);
    }
    w.into_bytes()
}

/// `PlayerLogout` (0x03).
#[must_use]
pub fn player_logout(account: &str) -> Vec<u8> {
    0x03_u8.packet(&[Str(account)])
}

/// `ChangeAccessLevel` (0x04, G31): set an account's access level on the login
/// server — a negative level bans it (`LoginController.setAccountAccessLevel`),
/// so the login server refuses that account's next login.
#[must_use]
pub fn change_access_level(account: &str, level: i32) -> Vec<u8> {
    0x04_u8.packet(&[I32(level), Str(account)])
}

/// `PlayerAuthRequest` (0x05). Note the field order: playOk first, then loginOk.
#[must_use]
pub fn player_auth_request(account: &str, key: &SessionKey) -> Vec<u8> {
    0x05_u8.packet(&[
        Str(account),
        I32(key.play_ok1),
        I32(key.play_ok2),
        I32(key.login_ok1),
        I32(key.login_ok2),
    ])
}

/// `ServerStatus` (0x06): a list of (attribute id, value) pairs.
#[must_use]
pub fn server_status(attributes: &[(i32, i32)]) -> Vec<u8> {
    let mut w = 0x06_u8.writer();
    w.write_i32(attributes.len() as i32);
    for (id, value) in attributes {
        w.write_i32(*id);
        w.write_i32(*value);
    }
    w.into_bytes()
}

/// `ReplyCharacters` (0x08): character count on this server + deletion times.
#[must_use]
pub fn reply_characters(account: &str, chars: u8, del_times: &[i64]) -> Vec<u8> {
    let times = del_times.iter().map(|&t| I64(t));
    counted(0x08, [Str(account), U8(chars)], times)
}

// ---- LS → GS (parsers) ----

/// `InitLS` (0x00): protocol revision + RSA modulus bytes.
pub struct InitLs {
    pub revision: i32,
    pub rsa_key: Vec<u8>,
}

impl InitLs {
    #[must_use]
    pub fn read(after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(after_opcode);
        let revision = r.read_i32()?;
        let size = usize::try_from(r.read_i32()?).ok()?;
        let rsa_key = r.read_bytes(size)?.to_vec();
        Some(Self { revision, rsa_key })
    }
}

/// `AuthResponse` (0x02): assigned server id + name.
pub struct AuthResponse {
    pub server_id: i32,
    pub server_name: String,
}

impl AuthResponse {
    #[must_use]
    pub fn read(after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(after_opcode);
        let server_id = i32::from(r.read_u8()?);
        let server_name = r.read_string()?;
        Some(Self {
            server_id,
            server_name,
        })
    }
}

/// `PlayerAuthResponse` (0x03).
pub struct PlayerAuthResponse {
    pub account: String,
    /// The key of the [`player_auth_request`] this answers. Not Java: `None`
    /// from a login server that does not send it.
    pub key: Option<SessionKey>,
    pub authed: bool,
}

/// The four numbers of a [`SessionKey`].
const SESSION_KEY_LEN: usize = 16;

impl PlayerAuthResponse {
    #[must_use]
    pub fn read(after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(after_opcode);
        let account = r.read_string()?;
        let authed = r.read_u8()? != 0;
        // Without a key there are still the link's checksum and padding here,
        // at most 11 bytes.
        let key = if r.remaining() >= SESSION_KEY_LEN {
            let (play1, play2) = (r.read_i32()?, r.read_i32()?);
            let (login1, login2) = (r.read_i32()?, r.read_i32()?);
            Some(SessionKey::new(login1, login2, play1, play2))
        } else {
            None
        };
        Some(Self {
            account,
            key,
            authed,
        })
    }
}

/// A single account-name field (`KickPlayer` 0x04, `RequestCharacters` 0x05).
#[must_use]
pub fn read_account(after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(after_opcode).read_string()
}

/// `ChangePasswordResponse` (0x06): the character's name and the line for it.
#[must_use]
pub fn read_change_password_response(after_opcode: &[u8]) -> Option<(String, String)> {
    let mut r = PacketReader::new(after_opcode);
    Some((r.read_string()?, r.read_string()?))
}

/// `LoginServerFail` (0x01): reason code.
#[must_use]
pub fn read_login_server_fail(after_opcode: &[u8]) -> Option<u8> {
    PacketReader::new(after_opcode).read_u8()
}

/// `LoginServerFail` reason strings (index by reason code).
pub const FAIL_REASONS: [&str; 8] = [
    "None",
    "Reason: ip banned",
    "Reason: ip reserved",
    "Reason: wrong hexid",
    "Reason: id reserved",
    "Reason: no free ID",
    "Not authed",
    "Reason: already logged in",
];
