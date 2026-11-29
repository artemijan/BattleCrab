//! The auto peel window (`serverpackets/autopeel`).

use super::{ex, opcodes};

/// `ExReadyItemAutoPeel`.
pub fn ex_ready_item_auto_peel(result: bool, item_object_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_READY_ITEM_AUTO_PEEL);
    w.write_u8(u8::from(result));
    w.write_i32(item_object_id);
    w.into_bytes()
}

/// `ExResultItemAutoPeel`: each reward with Java's zero announce level,
/// enchanted and grade color.
pub fn ex_result_item_auto_peel(
    result: bool,
    total_peel_count: i64,
    remaining_peel_count: i64,
    items: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESULT_ITEM_AUTO_PEEL);
    w.write_u8(u8::from(result));
    w.write_i64(total_peel_count);
    w.write_i64(remaining_peel_count);
    w.write_i32(items.len() as i32);
    for &(id, count) in items {
        w.write_i32(id);
        w.write_i64(count);
        w.write_i32(0);
        w.write_u8(0);
        w.write_u8(0);
    }
    w.into_bytes()
}

/// `ExStopItemAutoPeel`.
pub fn ex_stop_item_auto_peel(result: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_STOP_ITEM_AUTO_PEEL);
    w.write_u8(u8::from(result));
    w.into_bytes()
}
