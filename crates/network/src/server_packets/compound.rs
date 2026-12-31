//! The compound window's server packets. The flow is in
//! `game_loop::items::compound`.

/// The eleven reply packets that are just their opcode.
use super::opcodes;
use commons::network::Opcode;
#[must_use]
pub fn ex_compound_bare(opcode: i16) -> Vec<u8> {
    opcode.packet(&[])
}

/// `ExEnchantSucess`: the item made.
#[must_use]
pub fn ex_enchant_sucess(item_id: i32) -> Vec<u8> {
    opcodes::EX_ENCHANT_SUCESS.ints(&[item_id])
}

/// `ExEnchantFail`: the two item ids that went in (0 and 0 for the static
/// packet).
#[must_use]
pub fn ex_enchant_fail(item_one: i32, item_two: i32) -> Vec<u8> {
    opcodes::EX_ENCHANT_FAIL.ints(&[item_one, item_two])
}
