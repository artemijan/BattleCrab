//! The penalty item windows (`serverpackets/penaltyitemdrop`).

use super::{ex, opcodes};

/// One row of [`ex_penalty_item_list`].
#[derive(Debug, Clone, PartialEq)]
pub struct PenaltyItemRow {
    pub object_id: i32,
    pub date_lost_secs: i32,
    pub adena_price: i64,
    pub lcoin_price: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
}

/// `ExPenaltyItemDrop`: where the item fell, and which.
pub fn ex_penalty_item_drop(x: i32, y: i32, z: i32, item_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PENALTY_ITEM_DROP);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(item_id);
    w.into_bytes()
}

/// `ExPenaltyItemList`, with Java's observed constants.
pub fn ex_penalty_item_list(rows: &[PenaltyItemRow]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PENALTY_ITEM_LIST);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i32(r.object_id);
        w.write_i32(r.date_lost_secs);
        w.write_i64(r.adena_price);
        w.write_i32(r.lcoin_price);
        w.write_i32(49);
        w.write_i32(0);
        w.write_i16(0);
        w.write_i32(r.item_id);
        w.write_u8(0);
        w.write_i64(r.count);
        w.write_i32(1);
        w.write_i32(64);
        w.write_i32(0);
        w.write_i32(r.enchant_level);
        w.write_i16(0);
        w.write_u8(0);
        w.write_i32(-9999);
        w.write_i16(1);
        w.write_u8(0);
        w.write_i32(r.object_id);
    }
    w.into_bytes()
}

/// `ExPenaltyItemRestore`.
pub fn ex_penalty_item_restore() -> Vec<u8> {
    let mut w = ex(opcodes::EX_PENALTY_ITEM_RESTORE);
    w.write_u8(1);
    w.into_bytes()
}

/// `ExPenaltyItemInfo`: the list size, then 1.
pub fn ex_penalty_item_info(size: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PENALTY_ITEM_INFO);
    w.write_i32(size);
    w.write_i32(1);
    w.into_bytes()
}
