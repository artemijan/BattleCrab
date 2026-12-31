use commons::network::{
    Field::{Byte, I32, Str, U8},
    Opcode,
};
use commons::number::ToNumber;

pub use commons::crypt::gs_link::{GS_STATIC_BLOWFISH_KEY, gs_decrypt, gs_encrypt};

use crate::session::SessionKey;

/// The modulus is a signed big-endian integer: a leading zero byte when its top
/// bit is set.
#[must_use]
pub fn init_ls(protocol_rev: i32, modulus_java_bytes: &[u8]) -> Vec<u8> {
    let mut w = 0x00_u8.writer();
    w.write_i32(protocol_rev);
    w.write_i32(modulus_java_bytes.len().to_i32());
    w.write_bytes(modulus_java_bytes);
    w.into_bytes()
}

#[must_use]
pub fn login_server_fail(reason: u8) -> Vec<u8> {
    0x01_u8.packet(&[U8(reason)])
}

#[must_use]
pub fn auth_response(server_id: i32, server_name: &str) -> Vec<u8> {
    0x02_u8.packet(&[Byte(server_id), Str(server_name)])
}

/// The session key is appended so that an answer for one of two connections on
/// an account cannot let in or turn away the other; older game servers ignore
/// it.
#[must_use]
pub fn player_auth_response(account: &str, key: &SessionKey, ok: bool) -> Vec<u8> {
    0x03_u8.packet(&[
        Str(account),
        U8(u8::from(ok)),
        I32(key.play_ok1),
        I32(key.play_ok2),
        I32(key.login_ok1),
        I32(key.login_ok2),
    ])
}

#[must_use]
pub fn kick_player(account: &str) -> Vec<u8> {
    0x04_u8.packet(&[Str(account)])
}

#[must_use]
pub fn request_characters(account: &str) -> Vec<u8> {
    0x05_u8.packet(&[Str(account)])
}

#[must_use]
pub fn change_password_response(character_name: &str, message: &str) -> Vec<u8> {
    0x06_u8.packet(&[Str(character_name), Str(message)])
}
