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

/// One class's high-grade skills as `ExClassChangeUiOpen` lists them:
/// `(class id, [(skill id, level, sub-level)])`.
pub type HighGradeHistory = (i32, Vec<(i32, i32, i32)>);

/// `ExClassChangeUiOpen` — the coupon window: the classes the character has
/// been, whether the extraction offer is for the current class (1) or a past
/// one (2), every class's high-grade skills, and the extraction cost tier
/// (0 none, 1 heroic, 2 legendary).
pub fn ex_class_change_ui_open(
    prev_classes: &[i32],
    change_class_type: i32,
    history: &[HighGradeHistory],
    extract_type: u8,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CLASS_CHANGE_UI_OPEN);
    w.write_i32(prev_classes.len() as i32);
    for &class_id in prev_classes {
        w.write_i32(class_id);
    }
    w.write_i32(change_class_type);
    w.write_i32(history.len() as i32);
    for (class_id, skills) in history {
        w.write_i32(*class_id);
        w.write_i32(skills.len() as i32);
        for &(id, level, sub_level) in skills {
            w.write_i32(id);
            w.write_i32(level);
            w.write_i32(sub_level);
        }
    }
    w.write_u8(extract_type);
    w.into_bytes()
}

/// `ExClassChangeFail` — a dummy byte.
pub fn ex_class_change_fail() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CLASS_CHANGE_FAIL);
    w.write_u8(0);
    w.into_bytes()
}

/// `ExAcquireSkillResult(skillId, skillLevel, success, message)` — note the
/// inverted success byte Java writes (`!_success`).
pub fn ex_acquire_skill_result(skill_id: i32, level: i32, success: bool, message: i16) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ACQUIRE_SKILL_RESULT);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.write_u8(!success as u8);
    w.write_i32(message as i32);
    w.into_bytes()
}
