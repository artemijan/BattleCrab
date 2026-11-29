//! The compound window's packets: see `game_loop::items::compound`.

use super::{ex, opcodes};

/// The answers with no body: `ExEnchantOneOK`, `ExEnchantOneFail`,
/// `ExEnchantOneRemoveOK`, `ExEnchantOneRemoveFail`, `ExEnchantTwoFail`,
/// `ExEnchantTwoRemoveOK`, `ExEnchantTwoRemoveFail`,
/// `ExEnchantRetryToPutItemOk` and `ExEnchantRetryToPutItemFail`, by opcode.
pub fn ex_compound_answer(opcode: i16) -> Vec<u8> {
    ex(opcode).into_bytes()
}

/// `ExEnchantTwoOK` (0xFE:0x16F): the success percent, always 0 (the client
/// takes it from its data).
pub fn ex_enchant_two_ok() -> Vec<u8> {
    let mut w = ex(opcodes::EX_ENCHANT_TWO_OK);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExEnchantSucess` (0xFE:0x173): the reward's item id and enchant, sent on
/// a failure as well.
pub fn ex_enchant_success(item_id: i32, enchant: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ENCHANT_SUCCESS);
    w.write_i32(item_id);
    w.write_i32(enchant);
    w.into_bytes()
}

/// `ExEnchantFail` (0xFE:0x174): the two item ids, `STATIC_PACKET` with
/// both 0.
pub fn ex_enchant_fail(item_one: i32, item_two: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ENCHANT_FAIL);
    w.write_i32(item_one);
    w.write_i32(item_two);
    w.into_bytes()
}
