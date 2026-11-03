//! The achievement box's packets (`serverpackets/achievementbox`). The flow
//! lives in `game_loop/character/achievement_box.rs`.

use super::{ex, opcodes};

/// `ExSteadyBoxUiInit.OPEN_PRICE`: the L-Coins to open a box at once, by
/// box.
const OPEN_PRICE: [i64; 3] = [500, 1000, 1500];
/// `WAIT_TIME` and `TIME_PRICE`: the L-Coins to skip the wait, by minutes
/// left.
const WAIT_TIME: [i32; 5] = [0, 60, 180, 360, 540];
const TIME_PRICE: [i64; 5] = [100, 500, 1000, 1500, 2000];

/// `ExSteadyBoxUiInit`: the point targets, the PvP bar, the PvP season's
/// end, the prices, and the seconds `remaining` on the box being opened.
pub fn ex_steady_box_ui_init(
    points_for_reward: i32,
    pvp_points_for_reward: i32,
    pvp_enabled: bool,
    pvp_end_date: i32,
    lcoin_id: i32,
    remaining: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_STEADY_BOX_UI_INIT);
    w.write_i32(points_for_reward);
    w.write_i32(pvp_points_for_reward);
    w.write_i32(if pvp_enabled { 2 } else { 0 });
    w.write_i32(0); // event start time
    w.write_i32(pvp_end_date);
    w.write_i32(OPEN_PRICE.len() as i32);
    for (i, price) in OPEN_PRICE.iter().enumerate() {
        w.write_i32(i as i32 + 1);
        w.write_i32(lcoin_id);
        w.write_i64(*price);
    }
    w.write_i32(TIME_PRICE.len() as i32);
    for (wait, price) in WAIT_TIME.iter().zip(TIME_PRICE) {
        w.write_i32(*wait);
        w.write_i32(lcoin_id);
        w.write_i64(price);
    }
    w.write_i32(remaining.max(0));
    w.into_bytes()
}

/// `ExSteadyAllBoxUpdate`: the points, then each owned slot's `(state,
/// type)` ordinals, then the seconds `remaining`.
pub fn ex_steady_all_box_update(
    monster_points: i32,
    pvp_points: i32,
    slots: &[(i32, i32)],
    remaining: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_STEADY_ALL_BOX_UPDATE);
    w.write_i32(monster_points);
    w.write_i32(pvp_points);
    w.write_i32(slots.len() as i32);
    for (i, &(state, kind)) in slots.iter().enumerate() {
        w.write_i32(i as i32 + 1);
        w.write_i32(state);
        w.write_i32(kind);
    }
    w.write_i32(remaining.max(0));
    w.into_bytes()
}

/// `ExSteadyBoxReward`.
pub fn ex_steady_box_reward(slot: i32, item_id: i32, count: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_STEADY_BOX_REWARD);
    w.write_i32(slot);
    w.write_i32(item_id);
    w.write_i64(count);
    w.write_i32(0);
    w.into_bytes()
}
