//! The magic lamp (Java `serverpackets/magiclamp`).

use commons::network::PacketWriter;

use super::opcodes;

fn ex(opcode: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcode);
    w
}

/// `ExMagicLampInfo`: the lamp's exp over 10, then the bonus buff count,
/// then the bonus amount (Java's `_bonus` and `_count`, in that order).
pub fn ex_magic_lamp_info(exp_percentage: i32, bonus_buffs: i32, bonus_exp: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MAGICLAMP_INFO);
    w.write_i32(exp_percentage);
    w.write_i32(bonus_buffs);
    w.write_i32(bonus_exp);
    w.into_bytes()
}

/// `ExMagicLampResult(exp, grade)`.
pub fn ex_magic_lamp_result(exp: i32, grade: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MAGICLAMP_RESULT);
    w.write_i64(i64::from(exp));
    w.write_i32(grade);
    w.into_bytes()
}
