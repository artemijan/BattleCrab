//! The dual inventory (`serverpackets/dualinventory`).

use super::{ex, opcodes};

/// `ExDualInventorySwap`: the slot, success, stable swapping, and Java's
/// empty slot and henna lists.
pub fn ex_dual_inventory_swap(slot: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUAL_INVENTORY_INFO);
    w.write_u8(slot as u8);
    w.write_u8(1);
    w.write_u8(1);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_u8(0);
    w.write_u8(0);
    w.into_bytes()
}
