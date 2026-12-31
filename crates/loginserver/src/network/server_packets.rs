//! Ports of `loginserver/network/serverpackets/*` of the login flow. Each returns the packet body (opcode +
//! payload) — framing happens in the connection task.

use commons::network::{
    Field::{I32, U8},
    Opcode,
};
use commons::number::ToNumber;

use crate::enums::{AccountKickedReason, LoginFailReason, PlayFailReason};
use crate::session::SessionKey;

/// `LoginFail.java`.
#[must_use]
pub fn login_fail(reason: LoginFailReason) -> Vec<u8> {
    0x01_u8.packet(&[U8(reason as u8)])
}

/// `LoginOk.java` — the loginOk half of the session key.
#[must_use]
pub fn login_ok(key: &SessionKey) -> Vec<u8> {
    let mut w = 0x03_u8.writer();
    w.write_i32(key.login_ok1);
    w.write_i32(key.login_ok2);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_i32(0x0000_03ea);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_bytes(&[0u8; 16]);
    w.into_bytes()
}

/// `AccountKicked.java`.
#[must_use]
pub fn account_kicked(reason: AccountKickedReason) -> Vec<u8> {
    0x02_u8.ints(&[reason as i32])
}

/// `ServerList.java`. `chars_on_servers` is written only when present
/// (populated by `ReplyCharacters` — M5).
#[must_use]
pub fn server_list<S: std::hash::BuildHasher>(
    servers: &[crate::controller::ServerListEntry],
    last_server: i32,
    chars_on_servers: Option<&std::collections::HashMap<i32, i32, S>>,
) -> Vec<u8> {
    let mut w = 0x04_u8.writer();
    // The count is one byte.
    let servers = &servers[..servers.len().min(255)];
    w.write_u8(servers.len().to_u8());
    w.write_byte(last_server);
    for s in servers {
        w.write_u8(s.server_id);
        w.write_bytes(&s.ip);
        w.write_i32(s.port);
        w.write_u8(s.age_limit);
        w.write_u8(u8::from(s.pvp));
        w.write_i16(s.current_players.cast_signed());
        w.write_i16(s.max_players.cast_signed());
        w.write_u8(u8::from(s.up));
        w.write_i32(s.server_type);
        w.write_u8(u8::from(s.brackets));
    }
    w.write_i16(0xA4u16.cast_signed()); // unknown
    if let Some(chars) = chars_on_servers {
        for s in servers {
            w.write_u8(s.server_id);
            w.write_byte(*chars.get(&i32::from(s.server_id)).unwrap_or(&0));
        }
    }
    w.into_bytes()
}

/// `PlayOk.java` — the playOk half of the session key.
#[must_use]
pub fn play_ok(key: &SessionKey) -> Vec<u8> {
    0x07_u8.ints(&[key.play_ok1, key.play_ok2])
}

/// `PIAgreementCheck.java`.
#[must_use]
pub fn pi_agreement_check(account_id: i32, status: u8) -> Vec<u8> {
    0x11_u8.packet(&[I32(account_id), U8(status)])
}

/// `PIAgreementAck.java`.
#[must_use]
pub fn pi_agreement_ack(account_id: i32, status: u8) -> Vec<u8> {
    0x12_u8.packet(&[I32(account_id), U8(status)])
}

/// `PlayFail.java`.
#[must_use]
pub fn play_fail(reason: PlayFailReason) -> Vec<u8> {
    0x06_u8.packet(&[U8(reason as u8)])
}
