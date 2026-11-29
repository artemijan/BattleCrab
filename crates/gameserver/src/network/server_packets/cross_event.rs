//! The Cross Event board (Java `ExCrossEventData`, `ExCrossEventInfo`,
//! `ExCrossEventNormalReward`, `ExCrossEventRareReward`,
//! `ExCrossEventReset`).

use commons::network::PacketWriter;

use super::opcodes;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// `ExCrossEventData`: the cell rewards and the advanced rewards as (item
/// id, count), the reset fee in adena and the board's look.
pub fn ex_cross_event_data(
    cells: &[(i32, i64)],
    advanced: &[(i32, i64)],
    reset_cost: i64,
    display_id: i32,
) -> Vec<u8> {
    let mut w = header(opcodes::EX_CROSS_EVENT_DATA);
    for list in [cells, advanced] {
        w.write_i32(list.len() as i32);
        for &(id, count) in list {
            w.write_i32(id);
            w.write_i64(count);
        }
    }
    w.write_u8(0);
    w.write_u8(1);
    w.write_i32(57);
    w.write_i64(reset_cost);
    w.write_i32(display_id);
    w.into_bytes()
}

/// `ExCrossEventInfo`'s fields.
pub struct CrossEventInfo {
    pub open: [bool; 16],
    pub coupons: i32,
    pub advanced: i32,
    pub resets_left: i32,
    pub daily_resets: i32,
    pub end_time: i32,
}

/// `ExCrossEventInfo`.
pub fn ex_cross_event_info(v: &CrossEventInfo) -> Vec<u8> {
    let mut w = header(opcodes::EX_CROSS_EVENT_INFO);
    w.write_u8(1);
    w.write_i32(16);
    for open in v.open {
        w.write_i64(1);
        w.write_u8(u8::from(open));
    }
    w.write_i32(v.coupons);
    w.write_i32(v.advanced);
    w.write_i32(v.resets_left);
    w.write_i32(v.daily_resets);
    w.write_i64(i64::from(v.end_time));
    w.into_bytes()
}

/// `ExCrossEventNormalReward`: the opened cell and its amount.
pub fn ex_cross_event_normal_reward(vertical: i32, horizontal: i32, amount: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_CROSS_EVENT_NORMAL_REWARD);
    w.write_u8(1);
    w.write_i32(vertical);
    w.write_i32(horizontal);
    w.write_i32(amount);
    w.into_bytes()
}

/// `ExCrossEventRareReward`.
pub fn ex_cross_event_rare_reward(available: bool, item_id: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_CROSS_EVENT_RARE_REWARD);
    w.write_u8(u8::from(available));
    w.write_i64(i64::from(item_id));
    w.into_bytes()
}

/// `ExCrossEventReset`.
pub fn ex_cross_event_reset() -> Vec<u8> {
    let mut w = header(opcodes::EX_CROSS_EVENT_RESET);
    w.write_u8(1);
    w.into_bytes()
}
