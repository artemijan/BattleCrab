//! The SP pouch extract (`serverpackets/newskillenchant`).

use super::{ex, opcodes};

/// `ExSpExtractInfo`: Java's fixed pouch costs (each item block's size is
/// `calculatePacketSize` of a plain new item, 45) and the day's remaining
/// count of 5.
pub fn ex_sp_extract_info(pouch_id: i32, remaining: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SP_EXTRACT_INFO);
    w.write_i32(pouch_id);
    w.write_i32(1);
    w.write_i64(50_000_000);
    w.write_i32(100);
    w.write_i32(0);
    w.write_i16(45);
    w.write_i32(15624);
    w.write_i64(50_000_000);
    w.write_i16(45);
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i64(3_000_000);
    w.write_i16(45);
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i64(1);
    w.write_i32(remaining);
    w.write_i32(5);
    w.into_bytes()
}

/// `ExSpExtractItem`.
pub fn ex_sp_extract_item(pouch_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SP_EXTRACT_ITEM);
    w.write_u8(0);
    w.write_u8(0);
    w.write_i32(pouch_id);
    w.into_bytes()
}
