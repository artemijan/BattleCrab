//! Enchant window server packets: `ChooseInventoryItem` (opens the enchant
//! window for a scroll), the two `ExPutEnchant*ItemResult` acks, and
//! `EnchantResult` (the success/fail outcome); and the blessing scroll
//! window's five (`ExOpenBlessOptionScroll` and the `ExBlessOption*`
//! answers).

use commons::network::PacketWriter;

use super::{ex, opcodes};

/// `EnchantResult` result codes (Java `EnchantResult.*`).
pub mod enchant_result {
    pub const SUCCESS: i32 = 0;
    pub const FAIL: i32 = 1;
    pub const ERROR: i32 = 2;
    pub const BLESSED_FAIL: i32 = 3;
    pub const NO_CRYSTAL: i32 = 4;
    pub const SAFE_FAIL: i32 = 5;
    /// Essence's safe-scroll failure ("the enchant value is retained").
    pub const SAFE_FAIL_02: i32 = 10;
}

/// `ChangedEnchantTargetItemProbabilityList` (0xFE:0x2E6), the single-item
/// form: the item's total, base, support and passive rates in hundredths of
/// a percent, then `VariationProbPermyriad`.
pub fn changed_enchant_target_item_probability_list(
    item_oid: i32,
    total: i32,
    base: i32,
    support: i32,
    passive: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST);
    w.write_i32(1);
    w.write_i32(item_oid);
    w.write_i32(total);
    w.write_i32(base);
    w.write_i32(support);
    w.write_i32(passive);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExEnchantChallengePointInfo` (0xFE:0x2E7): per group, its points and the
/// recharges of its six options.
pub fn ex_enchant_challenge_point_info(groups: &[(i32, i32, [i32; 6])]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ENCHANT_CHALLENGE_POINT_INFO);
    w.write_i32(groups.len() as i32);
    for (group_id, points, recharges) in groups {
        w.write_i32(*group_id);
        w.write_i32(*points);
        for count in recharges {
            w.write_i32(*count);
        }
    }
    w.into_bytes()
}

/// `ExSetEnchantChallengePoint` (0xFE:0x2E8).
pub fn ex_set_enchant_challenge_point(result: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SET_ENCHANT_CHALLENGE_POINT);
    w.write_u8(result as u8);
    w.into_bytes()
}

/// `ExResetEnchantChallengePoint` (0xFE:0x2E9).
pub fn ex_reset_enchant_challenge_point(result: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_RESET_ENCHANT_CHALLENGE_POINT);
    w.write_u8(result as u8);
    w.into_bytes()
}

/// `ResetEnchantItemFailRewardInfo` (0xFE:0x2E5): what a failure would leave
/// — `(item id, count)`, if anything — with the last failure's challenge
/// group and points.
pub fn reset_enchant_item_fail_reward_info(
    item_oid: i32,
    challenge_group: i32,
    challenge_point: i32,
    reward: Option<(i32, i32)>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_RES_ENCHANT_ITEM_FAIL_REWARD_INFO);
    w.write_i32(item_oid);
    w.write_i32(challenge_group);
    w.write_i32(challenge_point);
    match reward {
        Some((item_id, count)) => {
            w.write_i32(1);
            w.write_i32(item_id);
            w.write_i32(count);
        }
        None => w.write_i32(0),
    }
    w.into_bytes()
}

/// `ExChangedEnchantTargetItemProbList` (0xFE:0x2E6), one `EnchantProbInfo`:
/// the same opcode as [`changed_enchant_target_item_probability_list`] without
/// its trailing int. `total` is capped at 10000.
pub fn ex_changed_enchant_target_item_prob_list(
    item_oid: i32,
    total: i32,
    base: i32,
    support: i32,
    item_skill: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST);
    w.write_i32(1);
    w.write_i32(item_oid);
    w.write_i32(total.min(10000));
    w.write_i32(base);
    w.write_i32(support);
    w.write_i32(item_skill);
    w.into_bytes()
}

/// Port of `serverpackets/ChooseInventoryItem` — tells the client to open the
/// enchant window for scroll `item_id` (sent by the `EnchantScrolls` handler).
pub fn choose_inventory_item(item_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CHOOSE_INVENTORY_ITEM);
    w.write_i32(item_id);
    w.into_bytes()
}

/// Port of `serverpackets/ExPutEnchantScrollItemResult` — acks the
/// scroll+target selection (`result` = scroll object id on success, 0 on
/// failure).
pub fn ex_put_enchant_scroll_item_result(result: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PUT_ENCHANT_SCROLL_ITEM_RESULT);
    w.write_i32(result);
    w.into_bytes()
}

/// Port of `serverpackets/ExPutEnchantTargetItemResult` — acks the target-item
/// selection (`result` = target object id on success, 0 on failure).
pub fn ex_put_enchant_target_item_result(result: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PUT_ENCHANT_TARGET_ITEM_RESULT);
    w.write_i32(result);
    w.into_bytes()
}

/// Port of `serverpackets/ExPutEnchantSupportItemResult` — acks the support
/// selection (`result` = support object id on success, 0 on failure).
pub fn ex_put_enchant_support_item_result(result: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT);
    w.write_i32(result);
    w.into_bytes()
}

/// Port of `serverpackets/ExRemoveEnchantSupportItemResult` — acks clearing the
/// support (empty body, Java `STATIC_PACKET`).
pub fn ex_remove_enchant_support_item_result() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_REMOVE_ENCHANT_SUPPORT_ITEM_RESULT);
    w.into_bytes()
}

/// Port of `serverpackets/EnchantResult` — the enchant outcome. `crystal` is
/// an (item id, count) holder: the crystals returned on a destroying failure,
/// or the enchanted item itself (count 1) when it survives. `additional` is a
/// destroy reward, `(0, 0)` for none; `enchant_level` the item's resulting
/// level.
pub fn enchant_result(
    result: i32,
    crystal: (i32, i64),
    additional: (i32, i64),
    enchant_level: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ENCHANT_RESULT);
    w.write_i32(result);
    w.write_i32(crystal.0);
    w.write_i64(crystal.1);
    w.write_i32(additional.0);
    w.write_i64(additional.1);
    w.write_i32(enchant_level);
    w.into_bytes()
}

/// `ExOpenBlessOptionScroll` (0xFE:0x275): the scroll's item id and
/// `(int) (BlessingChance * 100000f)`.
pub fn ex_open_bless_option_scroll(scroll_item_id: i32, blessing_chance: f64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_OPEN_BLESS_OPTION_SCROLL);
    w.write_i32(scroll_item_id);
    w.write_i32((blessing_chance * 100000.0) as i32);
    w.into_bytes()
}

/// `ExBlessOptionPutItem` (0xFE:0x276): `1` takes the item, `0` refuses it.
pub fn ex_bless_option_put_item(result: u8) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BLESS_OPTION_PUT_ITEM);
    w.write_u8(result);
    w.into_bytes()
}

/// `ExBlessOptionEnchant` (0xFE:0x277): the scroll's item id and an
/// [`enchant_result`] code.
pub fn ex_bless_option_enchant(scroll_item_id: i32, result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BLESS_OPTION_ENCHANT);
    w.write_i32(scroll_item_id);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExBlessOptionCancel` (0xFE:0x278).
pub fn ex_bless_option_cancel(result: u8) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BLESS_OPTION_CANCEL);
    w.write_u8(result);
    w.into_bytes()
}

/// `ExBlessOptionProbList` (0xFE:0x3B5): the two ids echoed, then two zero
/// ints.
pub fn ex_bless_option_prob_list(scroll_id: i32, item_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BLESS_OPTION_PROB_LIST);
    w.write_i32(scroll_id);
    w.write_i32(item_id);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExGetCrystalizingEstimation` — the crystallize window's rewards: id,
/// count, and the chance in thousandths of a percent (`(int) (chance * 1000)`).
pub fn ex_get_crystalizing_estimation(rewards: &[(i32, f64, i64)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_CRYSTALITEM_INFO);
    w.write_i32(rewards.len() as i32);
    for &(id, chance, count) in rewards {
        w.write_i32(id);
        w.write_i64(count);
        w.write_i32((chance * 1000.0) as i32);
    }
    w.into_bytes()
}

/// `ChangedEnchantTargetItemProbabilityList(player, true)`: one row per
/// multi-enchant slot, `(item oid, total, base, support, passive)`.
pub fn changed_enchant_target_item_probability_list_multi(
    rows: &[(i32, i32, i32, i32, i32)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST);
    w.write_i32(rows.len() as i32);
    for &(oid, total, base, support, passive) in rows {
        w.write_i32(oid);
        w.write_i32(total);
        w.write_i32(base);
        w.write_i32(support);
        w.write_i32(passive);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `ExResetSelectMultiEnchantScroll`.
pub fn ex_reset_select_multi_enchant_scroll(scroll_oid: i32, result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RES_SELECT_MULTI_ENCHANT_SCROLL);
    w.write_i32(scroll_oid);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExResultSetMultiEnchantItemList`.
pub fn ex_result_set_multi_enchant_item_list(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RES_SET_MULTI_ENCHANT_ITEM_LIST);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExResultMultiEnchantItemList`'s error form: a 0 byte.
pub fn ex_result_multi_enchant_item_list_error() -> Vec<u8> {
    let mut w = ex(opcodes::EX_RES_MULTI_ENCHANT_ITEM_LIST);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExResultMultiEnchantItemList`: the successes `(oid, level)`, the
/// failures (each `oid, 0`; an empty list writes its 0 count and another
/// 0), the fail rewards when sent, and the challenge points per group.
pub fn ex_result_multi_enchant_item_list(
    success: &[(i32, i32)],
    failure: &[i32],
    rewards: Option<&[(i32, i64)]>,
    challenge: &[(i32, i32)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RES_MULTI_ENCHANT_ITEM_LIST);
    w.write_u8(1);
    w.write_i32(success.len() as i32);
    for &(oid, level) in success {
        w.write_i32(oid);
        w.write_i32(level);
    }
    w.write_i32(failure.len() as i32);
    if failure.is_empty() {
        w.write_i32(0);
    }
    for &oid in failure {
        w.write_i32(oid);
        w.write_i32(0);
    }
    match rewards {
        Some(rewards) => {
            w.write_i32(rewards.len() as i32);
            for &(id, count) in rewards {
                w.write_i32(id);
                w.write_i32(count as i32);
            }
        }
        None => w.write_i32(0),
    }
    w.write_i32(challenge.len() as i32);
    for &(group, points) in challenge {
        w.write_i32(group);
        w.write_i32(points);
    }
    w.into_bytes()
}
