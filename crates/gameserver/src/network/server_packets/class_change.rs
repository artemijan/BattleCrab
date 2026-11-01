//! Essence class transfer (`serverpackets/classchange`).

use super::{ex, opcodes};

/// `ExClassChangeSetAlarm` — the opcode alone. The client answers it by
/// lighting the class-change button, which opens the transfer window.
pub fn ex_class_change_set_alarm() -> Vec<u8> {
    ex(opcodes::EX_CLASS_CHANGE_SET_ALARM).into_bytes()
}

/// `ExMax` — an `int 1`, sent ahead of every assassination-point maximum
/// update (Java marks it "TODO: Investigate this").
pub fn ex_max() -> Vec<u8> {
    let mut w = ex(opcodes::EX_MAX);
    w.write_i32(1);
    w.into_bytes()
}
