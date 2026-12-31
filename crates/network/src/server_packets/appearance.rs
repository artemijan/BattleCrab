//! Appearance-stone (shape-shifting) server packets. The flow lives in
//! `game_loop::items::appearance`.

use super::opcodes;
use commons::network::{
    Field::{I32, I64},
    Opcode,
};

/// `ExShapeShiftingResult` result values.
pub const SHAPE_SHIFTING_FAILED: i32 = 0;
pub const SHAPE_SHIFTING_SUCCESS: i32 = 1;
pub const SHAPE_SHIFTING_CLOSE: i32 = 2;

/// `ExChooseShapeShiftingItem` — open the window for a stone: the target
/// type and stone type ordinals, then the stone's item id.
#[must_use]
pub fn ex_choose_shape_shifting_item(target_type: i32, stone_type: i32, stone_id: i32) -> Vec<u8> {
    opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM.ints(&[target_type, stone_type, stone_id])
}

/// `ExPutShapeShiftingTargetItemResult` — 1 and the stone's adena cost, or
/// `FAILED` (0, 0).
#[must_use]
pub fn ex_put_shape_shifting_target_item_result(result: i32, price: i64) -> Vec<u8> {
    opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT.packet(&[I32(result), I64(price)])
}

/// `ExPutShapeShiftingExtractionItemResult` — 1 accepted, 0 refused.
#[must_use]
pub fn ex_put_shape_shifting_extraction_item_result(result: i32) -> Vec<u8> {
    opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT.ints(&[result])
}

/// `ExShapeShiftingResult` — the result, then the target's item id and the
/// look it took (both 0 for `FAILED` and `CLOSE`).
#[must_use]
pub fn ex_shape_shifting_result(result: i32, target_item_id: i32, extract_item_id: i32) -> Vec<u8> {
    opcodes::EX_SHAPE_SHIFTING_RESULT.ints(&[result, target_item_id, extract_item_id])
}
