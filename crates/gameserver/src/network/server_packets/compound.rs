//! The compound window's server packets. The flow is in
//! [`crate::game_loop::items::compound`].

use super::ex;
use super::opcodes;

/// The eleven reply packets that are just their opcode.
pub fn ex_compound_bare(opcode: i16) -> Vec<u8> {
    ex(opcode).into_bytes()
}

/// `ExEnchantSucess`: the item made.
pub fn ex_enchant_sucess(item_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ENCHANT_SUCESS);
    w.write_i32(item_id);
    w.into_bytes()
}

/// `ExEnchantFail`: the two item ids that went in (0 and 0 for the static
/// packet).
pub fn ex_enchant_fail(item_one: i32, item_two: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ENCHANT_FAIL);
    w.write_i32(item_one);
    w.write_i32(item_two);
    w.into_bytes()
}
