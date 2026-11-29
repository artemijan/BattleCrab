//! The second password packets.

use super::{ex, opcodes};

/// `Ex2ndPasswordCheck` window types.
pub const PASSWORD_CHECK_NEW: i32 = 0;
pub const PASSWORD_CHECK_PROMPT: i32 = 1;
pub const PASSWORD_CHECK_OK: i32 = 2;
/// `Ex2ndPasswordVerify` modes.
pub const PASSWORD_VERIFY_OK: i32 = 0;
pub const PASSWORD_VERIFY_WRONG: i32 = 1;
pub const PASSWORD_VERIFY_BAN: i32 = 2;
/// `Ex2ndPasswordAck` responses.
pub const PASSWORD_ACK_SUCCESS: i32 = 0;
pub const PASSWORD_ACK_WRONG_PATTERN: i32 = 1;

/// `Ex2ndPasswordCheck` (0xFE:0x108).
pub fn ex_2nd_password_check(window_type: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_2ND_PASSWORD_CHECK);
    w.write_i32(window_type);
    w.write_i32(0);
    w.into_bytes()
}

/// `Ex2ndPasswordVerify` (0xFE:0x109).
pub fn ex_2nd_password_verify(mode: i32, wrong_attempts: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_2ND_PASSWORD_VERIFY);
    w.write_i32(mode);
    w.write_i32(wrong_attempts);
    w.into_bytes()
}

/// `Ex2ndPasswordAck` (0xFE:0x10A).
pub fn ex_2nd_password_ack(status: u8, response: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_2ND_PASSWORD_ACK);
    w.write_u8(status);
    w.write_i32(i32::from(response == PASSWORD_ACK_WRONG_PATTERN));
    w.write_i32(0);
    w.into_bytes()
}
