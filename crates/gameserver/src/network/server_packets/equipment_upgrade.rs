//! `serverpackets/equipmentupgrade` and `equipmentupgradenormal`: see
//! `game_loop::items::equipment_upgrade`.

use super::{ex, opcodes};

/// `ExShowUpgradeSystem` (0xFE:0x1D0): opens the equipment upgrade window,
/// with Java's fixed flag, commission ratio and empty material arrays.
pub fn ex_show_upgrade_system() -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_UPGRADE_SYSTEM);
    w.write_i16(1); // Flag
    w.write_i16(100); // CommissionRatio
    w.write_i32(0); // MaterialItemId (array)
    w.write_i32(0); // MaterialRatio (array)
    w.into_bytes()
}

/// `ExUpgradeSystemResult` (0xFE:0x1D1): success (1) or failure (0), and
/// the new item's object id.
pub fn ex_upgrade_system_result(object_id: i32, success: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_UPGRADE_SYSTEM_RESULT);
    w.write_i16(success as i16);
    w.write_i32(object_id);
    w.into_bytes()
}

/// One item of `ExUpgradeSystemNormalResult`: `UniqueItemEnchantHolder`'s
/// object id, and the recipe line's item id, enchant and count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeResultItem {
    pub object_id: i32,
    pub item_id: i32,
    pub enchant: i32,
    pub count: i64,
}

fn write_result_items(w: &mut commons::network::PacketWriter, items: &[UpgradeResultItem]) {
    w.write_i32(items.len() as i32);
    for item in items {
        w.write_i32(item.object_id);
        w.write_i32(item.item_id);
        w.write_i32(item.enchant);
        w.write_i32(item.count as i32);
    }
}

/// `ExUpgradeSystemNormalResult` (0xFE:0x207): the result, the "upgrade
/// id", the success flag, the result items and the bonus items.
pub fn ex_upgrade_system_normal_result(
    result: i32,
    upgrade_id: i32,
    success: bool,
    items: &[UpgradeResultItem],
    bonus: &[UpgradeResultItem],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_UPGRADE_SYSTEM_NORMAL_RESULT);
    w.write_i16(result as i16);
    w.write_i32(upgrade_id);
    w.write_u8(u8::from(success));
    write_result_items(&mut w, items);
    w.write_u8(0); // is bonus
    write_result_items(&mut w, bonus);
    w.into_bytes()
}

/// `ExUpgradeSystemNormalResult.FAIL`.
pub fn ex_upgrade_system_normal_result_fail() -> Vec<u8> {
    ex_upgrade_system_normal_result(0, 0, false, &[], &[])
}
