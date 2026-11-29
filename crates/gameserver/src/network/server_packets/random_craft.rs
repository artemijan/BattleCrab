//! Random craft's packets (`serverpackets/randomcraft` and
//! `CreateSlotProbList`). The flow lives in
//! `game_loop/character/random_craft.rs`.

use super::{ex, opcodes};

/// `ExCraftInfo`: the full points, the points toward the next, and whether
/// the next refresh gives Sayha's Blessings.
pub fn ex_craft_info(full_points: i32, points: i32, sayha_roll: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_INFO);
    w.write_i32(full_points);
    w.write_i32(points);
    w.write_u8(sayha_roll as u8);
    w.into_bytes()
}

/// `ExCraftExtract`.
pub fn ex_craft_extract() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_EXTRACT);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExCraftRandomInfo`: five slots, each `(item id, count, locked, lock
/// left)`; a slot of item 0, or past the list, writes zeros.
pub fn ex_craft_random_info(slots: &[(i32, i64, bool, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_RANDOM_INFO);
    w.write_i32(5);
    let mut size = 5;
    for &(item_id, count, locked, lock_left) in slots {
        if item_id != 0 {
            w.write_u8(locked as u8);
            w.write_i32(lock_left);
            w.write_i32(item_id);
            w.write_i64(count);
        } else {
            w.write_u8(0);
            w.write_i32(0);
            w.write_i32(0);
            w.write_i64(0);
        }
        size -= 1;
    }
    for _ in 0..size.max(0) {
        w.write_u8(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i64(0);
    }
    w.into_bytes()
}

/// `ExCraftRandomLockSlot`.
pub fn ex_craft_random_lock_slot() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_RANDOM_LOCK_SLOT);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExCraftRandomRefresh`.
pub fn ex_craft_random_refresh() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_RANDOM_REFRESH);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExCraftRandomMake`: the item made.
pub fn ex_craft_random_make(item_id: i32, count: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_RANDOM_MAKE);
    w.write_u8(0); // close window
    w.write_i16(0x0F);
    w.write_i32(item_id);
    w.write_i64(count);
    w.write_u8(0); // enchant level
    w.into_bytes()
}

/// `CreateSlotProbList`: one slot's item and its chance, as millionths of
/// the truncated percent.
pub fn create_slot_prob_list(slot: i32, item_id: i32, count: i64, chance: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CRAFT_SLOT_PROB_LIST);
    w.write_i32(slot);
    w.write_i32(1);
    w.write_i32(item_id);
    w.write_i64(count);
    w.write_i32(chance);
    w.into_bytes()
}
