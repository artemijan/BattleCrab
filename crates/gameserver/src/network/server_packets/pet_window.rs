//! The Essence pet window: `serverpackets/pet` (`ExPetSkillList`,
//! `ExAcquirePetSkillResult`, `ShowPetExtractSystem`, `ResultPetExtractSystem`).

use super::{ex, opcodes};

/// `ExPetSkillList` (0xFE:0x274): `(id, level, reuse delay group)` per skill
/// the pet knows, the id after replacement.
pub fn ex_pet_skill_list(on_enter: bool, skills: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PET_SKILL_LIST);
    w.write_u8(u8::from(on_enter));
    w.write_i32(skills.len() as i32);
    for &(id, level, reuse_group) in skills {
        w.write_i32(id);
        w.write_i32(level);
        w.write_i32(reuse_group);
        w.write_u8(0);
        w.write_u8(0);
    }
    w.into_bytes()
}

/// `ExAcquirePetSkillResult` (0xFE:0x39F): the byte is `!success`.
pub fn ex_acquire_pet_skill_result(skill_id: i32, skill_level: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ACQUIRE_PET_SKILL_RESULT);
    w.write_u8(u8::from(!success));
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.into_bytes()
}

/// `ShowPetExtractSystem` (0xFE:0x280): opens the pet extraction window.
pub fn show_pet_extract_system() -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_PET_EXTRACT_SYSTEM);
    w.write_i32(0);
    w.into_bytes()
}

/// `ResultPetExtractSystem` (0xFE:0x281): success as an int.
pub fn result_pet_extract_system(success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESULT_PET_EXTRACT_SYSTEM);
    w.write_i32(i32::from(success));
    w.into_bytes()
}
