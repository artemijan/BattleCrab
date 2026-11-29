//! The Balthus Knights' lottery (Java `ExBalthusEvent`,
//! `ExBalthusEventJackpotUser`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ExBalthusEvent`'s fields, in the constructor's terms.
pub struct BalthusView {
    pub hour: i32,
    pub progress: i32,
    pub reward_item_id: i32,
    pub reward_tokens: i32,
    pub consolation_count: i32,
    pub participant: bool,
    pub running: bool,
}

/// `ExBalthusEvent`.
pub fn ex_balthus_event(v: &BalthusView) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_BALTHUS_EVENT);
    w.write_i32(v.hour);
    w.write_i32(v.progress);
    w.write_i32(v.reward_item_id);
    w.write_i32(v.reward_tokens);
    w.write_i32(v.consolation_count);
    w.write_i32(i32::from(v.participant));
    w.write_u8(u8::from(v.running));
    w.write_i32(v.hour * 60);
    w.into_bytes()
}
