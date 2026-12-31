//! LS→GS packets (`loginserverpackets/*`). The GS-link payload encryption lives
//! in `commons::crypt::gs_link` (shared with the game server); re-exported here
//! so existing call sites keep working.

use commons::network::{
    Field::{Byte, I32, Str, U8},
    Opcode,
};
use commons::number::ToNumber;

pub use commons::crypt::gs_link::{GS_STATIC_BLOWFISH_KEY, gs_decrypt, gs_encrypt};

use crate::session::SessionKey;

/// `InitLS`: protocol revision + RSA modulus (Java `BigInteger.toByteArray()`).
#[must_use]
pub fn init_ls(protocol_rev: i32, modulus_java_bytes: &[u8]) -> Vec<u8> {
    let mut w = 0x00_u8.writer();
    w.write_i32(protocol_rev);
    w.write_i32(modulus_java_bytes.len().to_i32());
    w.write_bytes(modulus_java_bytes);
    w.into_bytes()
}

/// `LoginServerFail`.
#[must_use]
pub fn login_server_fail(reason: u8) -> Vec<u8> {
    0x01_u8.packet(&[U8(reason)])
}

/// `AuthResponse`: assigned id + server name.
#[must_use]
pub fn auth_response(server_id: i32, server_name: &str) -> Vec<u8> {
    0x02_u8.packet(&[Byte(server_id), Str(server_name)])
}

/// `PlayerAuthResponse`, with the session key the question was about behind
/// Java's fields: two connections may name the same account, and the answer for
/// one must not let in, or turn away, the other. An older game server ignores
/// the key.
#[must_use]
pub fn player_auth_response(account: &str, key: &SessionKey, ok: bool) -> Vec<u8> {
    0x03_u8.packet(&[
        Str(account),
        U8(u8::from(ok)),
        // In the order of `PlayerAuthRequest`.
        I32(key.play_ok1),
        I32(key.play_ok2),
        I32(key.login_ok1),
        I32(key.login_ok2),
    ])
}

/// `KickPlayer`.
#[must_use]
pub fn kick_player(account: &str) -> Vec<u8> {
    0x04_u8.packet(&[Str(account)])
}

/// `RequestCharacters`.
#[must_use]
pub fn request_characters(account: &str) -> Vec<u8> {
    0x05_u8.packet(&[Str(account)])
}

/// `ChangePasswordResponse`.
#[must_use]
pub fn change_password_response(character_name: &str, message: &str) -> Vec<u8> {
    0x06_u8.packet(&[Str(character_name), Str(message)])
}
