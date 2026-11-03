//! The prison's packets (`serverpackets/prison`). The flow lives in
//! `game_loop/character/prison.rs`.

use super::{ex, opcodes};

/// `ExPrisonUserInfo`: the prison type, the item amount and the time left,
/// as the client asked.
pub fn ex_prison_user_info(prison_type: i32, item_amount: i32, remain_time: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PRISON_USER_INFO);
    w.write_u8(prison_type as u8);
    w.write_i32(item_amount);
    w.write_i32(remain_time);
    w.into_bytes()
}

/// `ExPrisonUserDonation`.
pub fn ex_prison_user_donation(success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PRISON_USER_DONATION);
    w.write_u8(success as u8);
    w.into_bytes()
}
