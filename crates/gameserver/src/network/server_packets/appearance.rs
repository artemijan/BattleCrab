//! Appearance-stone (shape-shifting) server packets. The flow lives in
//! [`crate::game_loop::items::appearance`].

use super::ex;
use super::opcodes;

/// `ExShapeShiftingResult` result values.
pub const SHAPE_SHIFTING_FAILED: i32 = 0;
pub const SHAPE_SHIFTING_SUCCESS: i32 = 1;
pub const SHAPE_SHIFTING_CLOSE: i32 = 2;

/// `ExChooseShapeShiftingItem` — open the window for a stone: the target
/// type and stone type ordinals, then the stone's item id.
pub fn ex_choose_shape_shifting_item(target_type: i32, stone_type: i32, stone_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM);
    w.write_i32(target_type);
    w.write_i32(stone_type);
    w.write_i32(stone_id);
    w.into_bytes()
}

/// `ExPutShapeShiftingTargetItemResult` — 1 and the stone's adena cost, or
/// `FAILED` (0, 0).
pub fn ex_put_shape_shifting_target_item_result(result: i32, price: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT);
    w.write_i32(result);
    w.write_i64(price);
    w.into_bytes()
}

/// `ExPutShapeShiftingExtractionItemResult` — 1 accepted, 0 refused.
pub fn ex_put_shape_shifting_extraction_item_result(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExShapeShiftingResult` — the result, then the target's item id and the
/// look it took (both 0 for `FAILED` and `CLOSE`).
pub fn ex_shape_shifting_result(result: i32, target_item_id: i32, extract_item_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHAPE_SHIFTING_RESULT);
    w.write_i32(result);
    w.write_i32(target_item_id);
    w.write_i32(extract_item_id);
    w.into_bytes()
}
