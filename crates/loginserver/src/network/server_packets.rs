//! Ports of `loginserver/network/serverpackets/*` of the login flow. Each returns the packet body (opcode +
//! payload) — framing happens in the connection task.

use commons::network::{
    Field::{I32, U8},
    Opcode,
};

use crate::enums::{AccountKickedReason, LoginFailReason, PlayFailReason};
use crate::session::SessionKey;

/// `LoginFail.java`.
pub fn login_fail(reason: LoginFailReason) -> Vec<u8> {
    0x01_u8.packet(&[U8(reason as u8)])
}

/// `LoginOk.java` — the loginOk half of the session key.
pub fn login_ok(key: &SessionKey) -> Vec<u8> {
    let mut w = 0x03_u8.writer();
    w.write_i32(key.login_ok1);
    w.write_i32(key.login_ok2);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_i32(0x000003ea);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_i32(0x00);
    w.write_bytes(&[0u8; 16]);
    w.into_bytes()
}

/// `AccountKicked.java`.
pub fn account_kicked(reason: AccountKickedReason) -> Vec<u8> {
    0x02_u8.ints(&[reason as i32])
}

/// `ServerList.java`. `chars_on_servers` is written only when present
/// (populated by ReplyCharacters — M5).
pub fn server_list(
    servers: &[crate::controller::ServerListEntry],
    last_server: i32,
    chars_on_servers: Option<&std::collections::HashMap<i32, i32>>,
) -> Vec<u8> {
    let mut w = 0x04_u8.writer();
    w.write_u8(servers.len() as u8);
    w.write_u8(last_server as u8);
    for s in servers {
        w.write_u8(s.server_id);
        w.write_bytes(&s.ip);
        w.write_i32(s.port);
        w.write_u8(s.age_limit);
        w.write_u8(if s.pvp { 0x01 } else { 0x00 });
        w.write_i16(s.current_players as i16);
        w.write_i16(s.max_players as i16);
        w.write_u8(if s.up { 0x01 } else { 0x00 });
        w.write_i32(s.server_type);
        w.write_u8(if s.brackets { 0x01 } else { 0x00 });
    }
    w.write_i16(0xA4u16 as i16); // unknown
    if let Some(chars) = chars_on_servers {
        for s in servers {
            w.write_u8(s.server_id);
            w.write_u8(*chars.get(&(s.server_id as i32)).unwrap_or(&0) as u8);
        }
    }
    w.into_bytes()
}

/// `PlayOk.java` — the playOk half of the session key.
pub fn play_ok(key: &SessionKey) -> Vec<u8> {
    0x07_u8.ints(&[key.play_ok1, key.play_ok2])
}

/// `PIAgreementCheck.java`.
pub fn pi_agreement_check(account_id: i32, status: u8) -> Vec<u8> {
    0x11_u8.packet(&[I32(account_id), U8(status)])
}

/// `PIAgreementAck.java`.
pub fn pi_agreement_ack(account_id: i32, status: u8) -> Vec<u8> {
    0x12_u8.packet(&[I32(account_id), U8(status)])
}

/// `PlayFail.java`.
pub fn play_fail(reason: PlayFailReason) -> Vec<u8> {
    0x06_u8.packet(&[U8(reason as u8)])
}
