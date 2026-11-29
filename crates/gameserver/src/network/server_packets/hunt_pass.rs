//! The Season Pass window (Java `serverpackets/huntpass`).

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::components::player::HuntPass;

fn ex(opcode: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcode);
    w
}

/// `HuntPassSimpleInfo`: the pass is on, and whether a reward waits.
pub fn hunt_pass_simple_info(pass: &HuntPass) -> Vec<u8> {
    let mut w = ex(opcodes::EX_L2PASS_SIMPLE_INFO);
    w.write_i32(1); // passInfos
    w.write_u8(0);
    w.write_u8(1); // isOn
    w.write_u8(u8::from(pass.reward_alert));
    w.write_i32(0);
    w.into_bytes()
}

/// `HuntPassInfo(player, interfaceType)`. `day_end` is the season's end,
/// epoch seconds.
pub fn hunt_pass_info(pass: &HuntPass, interface_type: i32, day_end: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_L2PASS_INFO);
    w.write_u8(interface_type as u8);
    w.write_i32(day_end); // LeftTime
    w.write_u8(u8::from(pass.premium));
    w.write_i32(pass.points);
    w.write_i32(pass.current_step);
    w.write_i32(pass.reward_step);
    w.write_i32(pass.premium_reward_step);
    w.into_bytes()
}

/// `HuntPassSayhasSupportInfo`: the sustention toggle, the seconds earned,
/// and the seconds used counting the running stretch. `now` in epoch seconds.
pub fn hunt_pass_sayha_support_info(pass: &HuntPass, now: i32) -> Vec<u8> {
    let running = if pass.toggle_start > 0 {
        now - pass.toggle_start
    } else {
        0
    };
    let mut w = ex(opcodes::EX_SAYHAS_SUPPORT_INFO);
    w.write_u8(u8::from(pass.sayha_on));
    w.write_i32(pass.sayha_available);
    w.write_i32(pass.sayha_used + running);
    w.into_bytes()
}
