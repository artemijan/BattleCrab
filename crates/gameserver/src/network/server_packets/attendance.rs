//! The attendance check (Java `serverpackets/attendance`).

use commons::network::PacketWriter;

use super::opcodes;
use crate::data::attendance_reward_data::AttendanceReward;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// `ExVipAttendanceList`'s state, read off the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttendanceListState {
    /// `RewardLCoinCheck`.
    pub lcoin_check: i32,
    /// `getAttendanceDelay()`, seconds.
    pub delay: i32,
    pub index: i32,
    pub available: bool,
    /// `getCurrentCycleDay()`: the real-days cycle's day, or the index.
    pub current_cycle_day: i32,
    pub match_real_days: bool,
    /// `AttendanceRewardsLoop` and the loop-reset flag: every day shows
    /// unclaimed.
    pub loop_reset: bool,
}

/// `ExVipAttendanceList`.
pub fn ex_vip_attendance_list(rewards: &[AttendanceReward], s: &AttendanceListState) -> Vec<u8> {
    let mut w = header(opcodes::EX_VIP_ATTENDANCE_LIST);
    w.write_i32(rewards.len() as i32);
    for r in rewards {
        w.write_i32(r.item_id);
        w.write_i64(r.count);
        w.write_u8(r.highlight as u8);
    }
    w.write_i32(s.lcoin_check);
    w.write_i32(s.delay);
    let reward_day = if s.loop_reset { 0 } else { s.index };
    // RollBookDay, AttendanceDay.
    let (roll_book_day, attendance_day) = match (s.match_real_days, s.available) {
        (true, true) => (s.current_cycle_day, s.index + 1),
        (true, false) => (s.current_cycle_day, s.index),
        (false, true) => (
            s.index + 1,
            if s.delay == 0 { s.index + 1 } else { s.index },
        ),
        (false, false) => (s.index, s.index),
    };
    w.write_u8(roll_book_day as u8);
    w.write_u8(attendance_day as u8);
    w.write_u8(reward_day as u8);
    // FollowBaseDay, twice.
    w.write_u8(0);
    w.write_u8(u8::from(!s.available));
    w.into_bytes()
}

/// `ExVipAttendanceItemList`.
pub fn ex_vip_attendance_item_list(rewards: &[AttendanceReward]) -> Vec<u8> {
    let mut w = header(opcodes::EX_VIP_ATTENDANCE_ITEMLIST);
    w.write_u8(0);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_u8(0);
    w.write_u8(0);
    w.write_u8(0);
    w.write_u8(rewards.len() as u8);
    for (i, r) in rewards.iter().enumerate() {
        w.write_i32(r.item_id);
        w.write_i64(r.count);
        w.write_u8(r.highlight as u8);
        // Every seventh day.
        w.write_u8(u8::from((i + 1) % 7 == 0));
    }
    w.write_u8(0);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExVipAttendanceCheck(ok)`.
pub fn ex_vip_attendance_check(ok: bool) -> Vec<u8> {
    let mut w = header(opcodes::EX_VIP_ATTENDANCE_CHECK);
    w.write_u8(u8::from(ok));
    w.into_bytes()
}

/// `ExVipAttendanceReward`: a byte 1.
pub fn ex_vip_attendance_reward() -> Vec<u8> {
    let mut w = header(opcodes::EX_VIP_ATTENDANCE_REWARD);
    w.write_u8(1);
    w.into_bytes()
}

/// `ExVipAttendanceNotify`: a byte 1.
pub fn ex_vip_attendance_notify() -> Vec<u8> {
    let mut w = header(opcodes::EX_VIP_ATTENDANCE_NOTIFY);
    w.write_u8(1);
    w.into_bytes()
}
