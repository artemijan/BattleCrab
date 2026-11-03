//! The purge window: `serverpackets/subjugation`.

use super::{ex, opcodes};

/// `ExSubjugationSidebar` (0xFE:0x2AB): the last purge category with its
/// points (1000000 is a full bar) and keys.
pub fn ex_subjugation_sidebar(last_category: i32, points: i32, keys: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SUBJUGATION_SIDEBAR);
    w.write_i32(last_category);
    w.write_i32(points);
    w.write_i32(keys);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExSubjugationList` (0xFE:0x2AC): `(category, points, keys, remaining
/// keys)` for every category the player has hunted in.
pub fn ex_subjugation_list(rows: &[(i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SUBJUGATION_LIST);
    w.write_i32(rows.len() as i32);
    for &(category, points, keys, remaining_keys) in rows {
        w.write_i32(category);
        w.write_i32(points);
        w.write_i32(keys);
        w.write_i32(remaining_keys);
    }
    w.into_bytes()
}

/// `ExSubjugationRanking` (0xFE:0x2AD): the top five as `(name, points)`,
/// each with its rank, then the category and the player's points and rank.
pub fn ex_subjugation_ranking(
    top: &[(String, i32)],
    category: i32,
    points: i32,
    rank: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SUBJUGATION_RANKING);
    w.write_i32(top.len() as i32);
    for (i, (name, points)) in top.iter().enumerate() {
        w.write_sized_string(name);
        w.write_i32(*points);
        w.write_i32(i as i32 + 1);
    }
    w.write_i32(category);
    w.write_i32(points);
    w.write_i32(rank);
    w.into_bytes()
}

/// `ExSubjugationGachaUI` (0xFE:0x2AE): the keys held and the gacha's rates,
/// times 100. `rates` is `None` for a category with no gacha.
pub fn ex_subjugation_gacha_ui(category: i32, keys: i32, rates: Option<&[(i32, f64)]>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SUBJUGATION_GACHA_UI);
    w.write_i32(category);
    w.write_i32(keys);
    let rates = rates.unwrap_or_default();
    w.write_i32(rates.len() as i32);
    for &(_, rate) in rates {
        w.write_i32((rate * 100.0) as i32);
    }
    w.into_bytes()
}

/// `ExSubjugationGacha` (0xFE:0x2AF): `(item id, count)` won.
pub fn ex_subjugation_gacha(rewards: &[(i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SUBJUGATION_GACHA);
    w.write_i32(rewards.len() as i32);
    for &(item_id, count) in rewards {
        w.write_i32(item_id);
        w.write_i32(count);
    }
    w.into_bytes()
}
