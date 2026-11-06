//! `serverpackets/equipmentupgrade`.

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
