use super::opcodes;
use commons::network::Opcode;
#[must_use]
pub fn ex_compound_bare(opcode: i16) -> Vec<u8> {
    opcode.packet(&[])
}

#[must_use]
pub fn ex_enchant_sucess(item_id: i32) -> Vec<u8> {
    opcodes::EX_ENCHANT_SUCESS.ints(&[item_id])
}

#[must_use]
pub fn ex_enchant_fail(item_one: i32, item_two: i32) -> Vec<u8> {
    opcodes::EX_ENCHANT_FAIL.ints(&[item_one, item_two])
}
