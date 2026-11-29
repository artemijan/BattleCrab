//! The appearance window packets (`serverpackets/appearance`): see
//! `game_loop::items::appearance`.

use super::{ex, opcodes};

/// `ExPutShapeShiftingTargetItemResult` and `ExShapeShiftingResult`'s
/// failure code.
pub const SHAPE_SHIFT_FAILED: i32 = 0;
/// Their success code.
pub const SHAPE_SHIFT_SUCCESS: i32 = 1;
/// `ExShapeShiftingResult.RESULT_CLOSE`.
pub const SHAPE_SHIFT_CLOSE: i32 = 2;

/// `ExChooseShapeShiftingItem` (0xFE:0x12C): the stone's target type
/// ordinal (`ALL` when it has several), its type ordinal and its item id.
pub fn ex_choose_shape_shifting_item(target_type: i32, kind: i32, stone_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM);
    w.write_i32(target_type);
    w.write_i32(kind);
    w.write_i32(stone_id);
    w.into_bytes()
}

/// `ExPutShapeShiftingTargetItemResult` (0xFE:0x12D): the result and the
/// price.
pub fn ex_put_shape_shifting_target_item_result(result: i32, price: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT);
    w.write_i32(result);
    w.write_i64(price);
    w.into_bytes()
}

/// `ExPutShapeShiftingExtractionItemResult` (0xFE:0x12E): 0 failed, 1
/// taken.
pub fn ex_put_shape_shifting_extraction_item_result(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExShapeShiftingResult` (0xFE:0x12F): the result, the target's item id
/// and the look's item id (both 0 unless a success).
pub fn ex_shape_shifting_result(result: i32, target_item_id: i32, extract_item_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHAPE_SHIFTING_RESULT);
    w.write_i32(result);
    w.write_i32(target_item_id);
    w.write_i32(extract_item_id);
    w.into_bytes()
}
