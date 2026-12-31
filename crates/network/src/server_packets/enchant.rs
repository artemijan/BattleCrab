use super::opcodes;
use commons::network::Opcode;

pub mod enchant_result {
    pub const SUCCESS: i32 = 0;
    pub const FAIL: i32 = 1;
    pub const ERROR: i32 = 2;
    pub const BLESSED_FAIL: i32 = 3;
    pub const NO_CRYSTAL: i32 = 4;
    pub const SAFE_FAIL: i32 = 5;
}

#[must_use]
pub fn choose_inventory_item(item_id: i32) -> Vec<u8> {
    opcodes::CHOOSE_INVENTORY_ITEM.ints(&[item_id])
}

/// `result` is the scroll's object id, 0 on failure.
#[must_use]
pub fn ex_put_enchant_scroll_item_result(result: i32) -> Vec<u8> {
    opcodes::EX_PUT_ENCHANT_SCROLL_ITEM_RESULT.ints(&[result])
}

/// `result` is the target's object id, 0 on failure.
#[must_use]
pub fn ex_put_enchant_target_item_result(result: i32) -> Vec<u8> {
    opcodes::EX_PUT_ENCHANT_TARGET_ITEM_RESULT.ints(&[result])
}

/// `result` is the support item's object id, 0 on failure.
#[must_use]
pub fn ex_put_enchant_support_item_result(result: i32) -> Vec<u8> {
    opcodes::EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT.ints(&[result])
}

#[must_use]
pub fn ex_remove_enchant_support_item_result() -> Vec<u8> {
    opcodes::EX_REMOVE_ENCHANT_SUPPORT_ITEM_RESULT.packet(&[])
}

/// `crystal` and `count` are the crystals returned by a destroying failure.
#[must_use]
pub fn enchant_result(
    result: i32,
    crystal: i32,
    count: i64,
    enchant_level: i32,
    options: [i32; 3],
) -> Vec<u8> {
    let mut w = opcodes::ENCHANT_RESULT.writer();
    w.write_i32(result);
    w.write_i32(crystal);
    w.write_i64(count);
    w.write_i32(enchant_level);
    for option in options {
        w.write_short(option);
    }
    w.into_bytes()
}
