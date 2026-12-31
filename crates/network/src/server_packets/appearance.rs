use super::opcodes;
use commons::network::{
    Field::{I32, I64},
    Opcode,
};

pub const SHAPE_SHIFTING_FAILED: i32 = 0;
pub const SHAPE_SHIFTING_SUCCESS: i32 = 1;
pub const SHAPE_SHIFTING_CLOSE: i32 = 2;

#[must_use]
pub fn ex_choose_shape_shifting_item(target_type: i32, stone_type: i32, stone_id: i32) -> Vec<u8> {
    opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM.ints(&[target_type, stone_type, stone_id])
}

/// 1 and the stone's adena cost, or (0, 0) on failure.
#[must_use]
pub fn ex_put_shape_shifting_target_item_result(result: i32, price: i64) -> Vec<u8> {
    opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT.packet(&[I32(result), I64(price)])
}

/// 1 accepted, 0 refused.
#[must_use]
pub fn ex_put_shape_shifting_extraction_item_result(result: i32) -> Vec<u8> {
    opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT.ints(&[result])
}

/// Both item ids are 0 for `FAILED` and `CLOSE`.
#[must_use]
pub fn ex_shape_shifting_result(result: i32, target_item_id: i32, extract_item_id: i32) -> Vec<u8> {
    opcodes::EX_SHAPE_SHIFTING_RESULT.ints(&[result, target_item_id, extract_item_id])
}
