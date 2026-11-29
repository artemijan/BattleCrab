//! The Black Coupon restore window (Java `ExItemRestoreOpen`,
//! `ItemRestoreList`, `ItemRestoreResult`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ExItemRestoreOpen`: the coupon used.
pub fn ex_item_restore_open(item_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ITEM_RESTORE_OPEN);
    w.write_i32(item_id);
    w.into_bytes()
}

/// `ItemRestoreList`: the category's ordinal, then each record as (broken
/// id, restore id, enchant level, index).
pub fn item_restore_list(category: u8, rows: &[(i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ITEM_RESTORE_LIST);
    w.write_u8(category);
    w.write_i32(rows.len() as i32);
    for &(broken, repair, enchant, index) in rows {
        w.write_i32(broken);
        w.write_i32(repair);
        w.write_u8(enchant as u8);
        w.write_u8(index as u8);
    }
    w.into_bytes()
}

/// `ItemRestoreResult`: 0 success, 1 failure.
pub fn item_restore_result(kind: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ITEM_RESTORE);
    w.write_u8(kind);
    w.into_bytes()
}
