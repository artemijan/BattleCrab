//! The unique gacha (Java `serverpackets/gacha`'s `UniqueGacha*`).

use commons::network::PacketWriter;

use super::opcodes;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// One reward as the packets show it: `(rank, item id, count, chance)`, the
/// rank by client id and the chance in millionths.
pub type GachaRewardView = (i32, i32, i64, i32);

/// `UniqueGachaSidebarInfo.GACHA_ON` / `GACHA_OFF`.
pub fn unique_gacha_sidebar_info(on: bool) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_SIDEBAR_INFO);
    w.write_u8(u8::from(on));
    w.into_bytes()
}

/// What `UniqueGachaOpen` shows; the full info half only with `full_info`
/// 1, as in Java.
pub struct GachaOpenView<'a> {
    pub open_mode: u8,
    pub full_info: u8,
    pub currency_count: i64,
    pub steps_to_guaranteed: i32,
    pub remaining_time: i32,
    pub show_probability: bool,
    pub visible: &'a [GachaRewardView],
    pub total_reward_count: i32,
    pub rewards: &'a [GachaRewardView],
    pub currency_item_id: i32,
    pub game_costs: &'a [(i32, i64)],
}

/// `UniqueGachaOpen`.
pub fn unique_gacha_open(v: &GachaOpenView<'_>) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_OPEN);
    w.write_u8(v.open_mode);
    w.write_u8(0);
    w.write_i64(v.currency_count);
    w.write_i32(v.steps_to_guaranteed);
    w.write_i32(v.remaining_time);
    w.write_u8(v.full_info);
    w.write_u8(u8::from(v.show_probability));
    let chance = |c: i32| {
        if v.show_probability {
            f64::from(c) / 1_000_000.0
        } else {
            0.0
        }
    };
    let reward = |w: &mut PacketWriter, &(rank, id, count, c): &GachaRewardView| {
        w.write_i16(2 + 1 + 4 + 8);
        w.write_u8(rank as u8);
        w.write_i32(id);
        w.write_i64(count);
        w.write_f64(chance(c));
    };
    if v.full_info == 1 {
        w.write_i32(v.visible.len() as i32);
        for r in v.visible {
            reward(&mut w, r);
        }
        w.write_i32(v.total_reward_count);
        for r in v.rewards {
            reward(&mut w, r);
        }
        w.write_u8(1);
        w.write_i32(v.currency_item_id);
        w.write_i32(v.game_costs.len() as i32);
        for &(games, cost) in v.game_costs {
            w.write_i32(games);
            w.write_i64(cost);
        }
    } else {
        w.write_i32(0);
        w.write_i32(0);
        w.write_u8(0);
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `UniqueGachaGame`: `rewards` are `(rank, item id, count)`.
pub fn unique_gacha_game(
    success: bool,
    currency_count: i64,
    steps_to_guaranteed: i32,
    rare: bool,
    rewards: &[(i32, i32, i64)],
) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_GAME);
    w.write_u8(u8::from(success));
    w.write_i64(currency_count);
    w.write_i32(steps_to_guaranteed);
    w.write_u8(u8::from(rare));
    w.write_i32(rewards.len() as i32);
    for &(rank, id, count) in rewards {
        w.write_u8(rank as u8);
        w.write_i32(id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `UniqueGachaInvenAddItem`: `(item id, count)`.
pub fn unique_gacha_inven_add_item(rewards: &[(i32, i64)]) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_INVEN_ADD_ITEM);
    w.write_i32(rewards.len() as i32);
    for &(id, count) in rewards {
        w.write_i32(id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `UniqueGachaInvenGetItem`.
pub fn unique_gacha_inven_get_item(result: bool) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_INVEN_GET_ITEM);
    w.write_u8(u8::from(result));
    w.into_bytes()
}

/// `UniqueGachaInvenItemList`: one page of `(display id, count)`.
pub fn unique_gacha_inven_item_list(page: i32, pages: i32, items: &[(i32, i64)]) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_INVEN_ITEM_LIST);
    w.write_u8(page as u8);
    w.write_u8(pages as u8);
    w.write_i32(items.len() as i32);
    for &(id, count) in items {
        w.write_i32(id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `UniqueGachaHistory`: `(rank, item id, count, seconds ago)`.
pub fn unique_gacha_history(entries: &[(i32, i32, i64, i32)]) -> Vec<u8> {
    let mut w = header(opcodes::EX_UNIQUE_GACHA_HISTORY);
    w.write_i32(entries.len() as i32);
    for &(rank, id, count, ago) in entries {
        w.write_i16(2 + 1 + 4 + 8);
        w.write_u8(rank as u8);
        w.write_i32(id);
        w.write_i64(count);
        w.write_i32(ago);
    }
    w.into_bytes()
}
