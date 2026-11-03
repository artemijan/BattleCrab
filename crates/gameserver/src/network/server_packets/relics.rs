//! The relic window's packets (`serverpackets/relics`). The flow lives in
//! `game_loop/character/relics.rs`.

use super::{ex, opcodes};
use crate::db::{RelicCollectionRow, RelicRow};

/// The grade slots `ExRelicsExchangeList` and `ExRelicsPointInfo` list
/// (`RelicGrade.values()`), and the 165 points of a full one.
const GRADES: i32 = 9;
pub const RELIC_EXCHANGE_MAX_POINTS: i32 = 165;

/// Summoned relics would be set to index 300 and up until confirmed.
pub const UNCONFIRMED_INDEX: i32 = 300;

/// `ExRelicsActiveInfo`.
pub fn ex_relics_active_info(relic_id: i32, relic_level: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_ACTIVE_INFO);
    w.write_i32(relic_id);
    w.write_i32(relic_level);
    w.into_bytes()
}

/// `ExRelicsList`: the confirmed relics, between the guessed id bounds 1 and
/// 140.
pub fn ex_relics_list(relics: &[RelicRow]) -> Vec<u8> {
    let confirmed: Vec<&RelicRow> = relics
        .iter()
        .filter(|r| r.index < UNCONFIRMED_INDEX)
        .collect();
    let mut w = ex(opcodes::EX_RELICS_LIST);
    w.write_i32(1);
    w.write_i32(140);
    w.write_i32(confirmed.len() as i32);
    for r in confirmed {
        w.write_i32(r.relic_id);
        w.write_i32(r.level);
        w.write_i32(r.count);
    }
    w.into_bytes()
}

/// `ExRelicsCollectionInfo`: each collection with a registered relic, in the
/// order of its first registration, with whether `complete_count(id)` is
/// reached and its relics. Page 1 of 82.
pub fn ex_relics_collection_info(
    collections: &[RelicCollectionRow],
    complete_count: impl Fn(i32) -> i32,
) -> Vec<u8> {
    let mut ids: Vec<i32> = Vec::new();
    for c in collections {
        if !ids.contains(&c.collection_id) {
            ids.push(c.collection_id);
        }
    }
    let mut w = ex(opcodes::EX_RELICS_COLLECTION_INFO);
    w.write_i32(1);
    w.write_i32(82);
    w.write_i32(ids.len() as i32);
    for id in ids {
        w.write_i32(id);
        let entries: Vec<&RelicCollectionRow> = collections
            .iter()
            .filter(|c| c.collection_id == id)
            .collect();
        w.write_u8(u8::from(entries.len() as i32 == complete_count(id)));
        w.write_i32(entries.len() as i32);
        for c in entries {
            w.write_i32(c.relic_id);
            w.write_i32(c.level);
        }
    }
    w.into_bytes()
}

/// `ExRelicsExchangeList`: each grade slot's points out of 165. `points`
/// reads `RELIC_EXCHANGE_REMAIN_<grade>`.
pub fn ex_relics_exchange_list(points: impl Fn(i32) -> i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_EXCHANGE_LIST);
    w.write_i32(GRADES);
    for grade in 0..GRADES {
        w.write_i32(grade);
        w.write_i32(0); // nRelicsID
        w.write_i32(points(grade));
        w.write_i32(RELIC_EXCHANGE_MAX_POINTS);
        w.write_i32(0); // nEndTime
    }
    w.into_bytes()
}

/// `ExRelicsPointInfo`: each grade slot's points, the points one compound
/// adds (`165 / limit`) and `RelicGuaranteedCompoundLimit`. `None` for a
/// limit of 0, which throws in Java's writer.
pub fn ex_relics_point_info(points: impl Fn(i32) -> i32, limit: i32) -> Option<Vec<u8>> {
    let per_attempt = RELIC_EXCHANGE_MAX_POINTS.checked_div(limit)?;
    let mut w = ex(opcodes::EX_RELICS_POINT_INFO);
    w.write_i32(GRADES);
    for grade in 0..GRADES {
        w.write_i32(grade);
        w.write_i32(points(grade));
        w.write_i32(per_attempt);
        w.write_i32(limit);
    }
    Some(w.into_bytes())
}

/// `ExRelicsExchange`.
pub fn ex_relics_exchange(
    index: i32,
    success: bool,
    remain: i32,
    max: i32,
    relic_id: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_EXCHANGE);
    w.write_i32(index);
    w.write_u8(u8::from(success));
    w.write_i32(remain);
    w.write_i32(max);
    w.write_i32(relic_id);
    w.into_bytes()
}

/// `ExRelicsSummonList`: the active summon categories, with no remaining
/// time.
pub fn ex_relics_summon_list(category_ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_SUMMON_LIST);
    w.write_i32(category_ids.len() as i32);
    for &id in category_ids {
        w.write_i32(id);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `RelicsProbList`: `(relic id, chance)` in order.
pub fn relics_prob_list(kind: i32, value: i32, relics: &[(i32, i64)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_PROB_LIST);
    w.write_i32(kind);
    w.write_i32(value);
    w.write_i32(relics.len() as i32);
    for &(id, chance) in relics {
        w.write_i32(id);
        w.write_i64(chance);
    }
    w.into_bytes()
}

/// `ExRelicsUpdateList` of `size` copies of one relic.
pub fn ex_relics_update_list(size: i32, relic_id: i32, level: i32, count: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_UPDATE_LIST);
    w.write_i32(size);
    for _ in 0..size {
        w.write_i32(relic_id);
        w.write_i32(level);
        w.write_i32(count);
    }
    w.into_bytes()
}

/// `ExRelicsAnnounce`: who summoned which relic.
pub fn ex_relics_announce(name: &str, relic_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_ANNOUNCE);
    w.write_sized_string(name);
    w.write_i32(relic_id);
    w.into_bytes()
}

/// `ExRelicsSummonResult`: the coupon item id or the category id, and the
/// relics. Java writes nothing, not even the id, for no relics.
pub fn ex_relics_summon_result(source_id: i32, relics: &[i32]) -> Option<Vec<u8>> {
    if relics.is_empty() {
        return None;
    }
    let mut w = ex(opcodes::EX_RELICS_SUMMON_RESULT);
    w.write_u8(1);
    w.write_i32(source_id);
    w.write_i32(relics.len() as i32);
    for &id in relics {
        w.write_i32(id);
    }
    Some(w.into_bytes())
}

/// `ExRelicsCollectionUpdate`: the opcode alone, or one collection the
/// relic completed: `(collection id, complete, relic id, relic level)`.
pub fn ex_relics_collection_update(completed: Option<(i32, bool, i32, i32)>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_COLLECTION_UPDATE);
    if let Some((collection_id, complete, relic_id, relic_level)) = completed {
        w.write_i32(1);
        w.write_i32(collection_id);
        w.write_u8(complete as u8);
        w.write_i32(1);
        w.write_i32(1);
        w.write_i32(relic_id);
        w.write_i32(relic_level);
    }
    w.into_bytes()
}

/// `ExRelicsCollectionCompleteAnnounce`.
pub fn ex_relics_collection_complete_announce(collection_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_COLLECTION_COMPLETE_ANNOUNCE);
    w.write_i32(collection_id);
    w.into_bytes()
}

/// `ExRelicsCombination`: the successes, then the failures, and a fixed
/// empty item list Java follows with one item it does not count.
pub fn ex_relics_combination(success: &[i32], fail: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_COMBINATION);
    w.write_u8(1);
    w.write_i32((success.len() + fail.len()) as i32);
    for &id in success.iter().chain(fail) {
        w.write_i32(id);
    }
    w.write_i32(0);
    w.write_i32(1);
    w.write_i64(1);
    w.into_bytes()
}

/// `ExRelicsExchangeConfirm`.
pub fn ex_relics_exchange_confirm(index: i32, result: bool, relic_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_EXCHANGE_CONFIRM);
    w.write_i32(index);
    w.write_u8(result as u8);
    w.write_i32(relic_id);
    w.into_bytes()
}

/// `ExRelicsUpgrade`.
pub fn ex_relics_upgrade(success: bool, relic_id: i32, relic_level: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RELICS_UPGRADE);
    w.write_u8(success as u8);
    w.write_i32(relic_id);
    w.write_i32(relic_level);
    w.into_bytes()
}
