//! The probability windows the client asks for item by item:
//! `CreateItemProbList`, `VariationProbList`, `ExUpgradeSystemProbList` and
//! `CombinationProbList`.

use super::{ex, opcodes};

/// One `CreateItemProbList` row: id, `minEnchant`, `min` count.
pub type CreateItemRow = (i32, i32, i64);

/// `CreateItemProbList`: the guaranteed products (chance 100000), the
/// random ones, each with a zero chance, then Java's empty multi list.
pub fn create_item_prob_list(
    item_id: i32,
    guaranteed: &[CreateItemRow],
    random: &[CreateItemRow],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CREATE_ITEM_PROB_LIST);
    w.write_i32(item_id);
    for list in [guaranteed, random] {
        w.write_i32(list.len() as i32);
        for &(id, enchant, count) in list {
            w.write_i32(id);
            w.write_i32(enchant);
            w.write_i64(count);
            w.write_i64(0);
        }
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `VariationProbList`: one page of every group's options, the chance as
/// `(long) (chance * 1000000)`.
pub fn variation_prob_list(
    refinery_id: i32,
    target_item_id: i32,
    groups: &[Vec<(i32, f64)>; 3],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_VARIATION_PROB_LIST);
    w.write_i32(refinery_id);
    w.write_i32(target_item_id);
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(groups.iter().map(Vec::len).sum::<usize>() as i32);
    for (order, group) in groups.iter().enumerate() {
        for &(id, chance) in group {
            w.write_i32(order as i32 + 1);
            w.write_i32(id);
            w.write_i64((chance * 1_000_000.0) as i64);
        }
    }
    w.into_bytes()
}

/// `ExUpgradeSystemProbList`: both chances times 10000.
pub fn ex_upgrade_system_prob_list(kind: i32, upgrade_id: i32, chance: f64, bonus: f64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_UPGRADE_SYSTEM_PROB_LIST);
    w.write_i32(kind);
    w.write_i32(upgrade_id);
    w.write_i32((chance * 10000.0) as i32);
    w.write_i32((bonus * 10000.0) as i32);
    w.into_bytes()
}

/// `CombinationProbList`: the two slots and the float chance times 10000.
pub fn combination_prob_list(one: i32, two: i32, chance: f32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_COMBINATION_PROB_LIST);
    w.write_i32(one);
    w.write_i32(two);
    w.write_i32((chance * 10000.0) as i32);
    w.into_bytes()
}
