//! Essence class transfer (`serverpackets/classchange`).

use super::{ex, opcodes};

/// `ExClassChangeSetAlarm` — the opcode alone. The client answers it by
/// lighting the class-change button, which opens the transfer window.
pub fn ex_class_change_set_alarm() -> Vec<u8> {
    ex(opcodes::EX_CLASS_CHANGE_SET_ALARM).into_bytes()
}
