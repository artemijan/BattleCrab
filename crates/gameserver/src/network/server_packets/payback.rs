//! Golden Wheel's payback window (Java `PaybackList`, `PaybackGiveReward`,
//! `PaybackUILauncher`).

use commons::network::PacketWriter;

use super::opcodes;

/// One payback row: its rewards as (item id, count), its id, the coins it
/// needs and the player's status (1 taken).
pub struct PaybackRow<'a> {
    pub rewards: &'a [(i32, i64)],
    pub id: i32,
    pub count: i64,
    pub status: i32,
}

/// `PaybackList`.
pub fn payback_list(
    rows: &[PaybackRow],
    event_id: i32,
    end_seconds: i32,
    coin_id: i32,
    consumed: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PAYBACK_LIST);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.rewards.len() as i32);
        for &(id, count) in row.rewards {
            w.write_i32(id);
            w.write_i32(count as i32);
        }
        w.write_u8(row.id as u8);
        w.write_i32(row.count as i32);
        w.write_u8(row.status as u8);
    }
    w.write_u8(event_id as u8);
    w.write_i32(end_seconds);
    w.write_i32(coin_id);
    w.write_i32(consumed);
    w.into_bytes()
}

/// `PaybackGiveReward`.
pub fn payback_give_reward(status: bool, event_id: i32, index: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PAYBACK_GIVE_REWARD);
    w.write_u8(u8::from(status));
    w.write_u8(event_id as u8);
    w.write_i32(index);
    w.into_bytes()
}

/// `PaybackUILauncher`: shows or hides the event's button.
pub fn payback_ui_launcher(enabled: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PAYBACK_UI_LAUNCHER);
    w.write_u8(u8::from(enabled));
    w.into_bytes()
}
