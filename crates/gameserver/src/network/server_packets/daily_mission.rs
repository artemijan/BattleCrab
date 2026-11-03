//! The Essence daily mission window: `serverpackets/dailymission`
//! (`ExOneDayReceiveRewardList`, `ExConnectedTimeAndGettableReward`,
//! `ExMissionLevelRewardList`).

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

/// `ExMissionLevelRewardList`'s fields after the reward rows.
pub struct MissionLevelInfo {
    pub level: i32,
    pub percent: i32,
    pub year: i32,
    pub month: i32,
    pub available: i32,
    pub extra_available: bool,
}

/// `ExMissionLevelRewardList` (0xFE:0x2F7): the reward rows as
/// `(type, level, state)`, then the level, the percent towards the next,
/// the season and the claimable counts.
pub fn ex_mission_level_reward_list(rows: &[(i32, i32, i32)], info: &MissionLevelInfo) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MISSION_LEVEL_REWARD_LIST);
    w.write_i32(rows.len() as i32);
    for &(kind, level, state) in rows {
        w.write_i32(kind);
        w.write_i32(level);
        w.write_i32(state);
    }
    w.write_i32(info.level);
    w.write_i32(info.percent);
    w.write_i32(info.year);
    w.write_i32(info.month);
    w.write_i32(info.available);
    w.write_i32(i32::from(info.extra_available));
    w.write_i32(0); // RemainSeasonTime
    w.write_u8(0); // AccountLevelJumped
    w.into_bytes()
}
