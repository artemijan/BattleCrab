//! The commission packets. Only `ExCloseCommission` can be sent: see
//! `game_loop::commerce::commission`.

use super::{ex, opcodes};

/// `ExCloseCommission` (0xFE:0x115).
pub fn ex_close_commission() -> Vec<u8> {
    ex(opcodes::EX_CLOSE_COMMISSION).into_bytes()
}
