//! The Essence daily mission window: `serverpackets/dailymission`
//! (`ExOneDayReceiveRewardList`, `ExConnectedTimeAndGettableReward`).

use super::{ex, opcodes};

/// One mission row: id, status, progress, required completions.
pub struct MissionRow {
    pub id: i32,
    pub status: i32,
    pub progress: i32,
    pub required: i32,
}

/// `ExOneDayReceiveRewardList` (0xFE:0x1AB): the reset countdowns in
/// seconds, the class, the weekday (Monday = 0) and the rows.
pub fn ex_one_day_receive_reward_list(
    remain: (i32, i32, i32),
    class_id: i32,
    day_of_week: i32,
    rows: &[MissionRow],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ONE_DAY_REWARD_LIST);
    w.write_i32(remain.0);
    w.write_i32(remain.1);
    w.write_i32(remain.2);
    w.write_u8(0x17);
    w.write_i32(class_id);
    w.write_i32(day_of_week);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i16(r.id as i16);
        w.write_u8(r.status as u8);
        w.write_u8(u8::from(r.required > 1));
        w.write_i32(r.progress);
        w.write_i32(r.required);
    }
    w.into_bytes()
}

/// `ExConnectedTimeAndGettableReward` (0xFE:0x1AC): the claimable count in
/// the second of twelve ints.
pub fn ex_connected_time_and_gettable_reward(available: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ONE_DAY_REWARD_INFO);
    w.write_i32(0);
    w.write_i32(available);
    for _ in 0..10 {
        w.write_i32(0);
    }
    w.into_bytes()
}
