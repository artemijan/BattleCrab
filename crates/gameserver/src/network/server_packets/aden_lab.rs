//! The Aden laboratory's packets (`serverpackets/adenlab`). The flow lives
//! in `game_loop/character/aden_lab.rs`.

use std::collections::BTreeMap;

use super::{ex, opcodes};

/// `ExAdenLabBossList`: the boss ids as the client asked for them.
pub fn ex_aden_lab_boss_list(boss_ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_BOSS_LIST);
    w.write_i32(boss_ids.len() as i32);
    for &id in boss_ids {
        w.write_i32(id);
    }
    w.into_bytes()
}

/// `ExAdenLabBossUnlock`.
pub fn ex_aden_lab_boss_unlock(boss_id: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_UNLOCK_BOSS);
    w.write_i32(boss_id);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// `ExAdenLabBossInfo`: the unlocked page, the transcend level, two unknown
/// daily counts (0), and each confirmed special page's stage levels.
pub fn ex_aden_lab_boss_info(
    boss_id: i32,
    unlocked_page: i32,
    transcend_level: i32,
    special_pages: &BTreeMap<i32, BTreeMap<i32, i32>>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_BOSS_INFO);
    w.write_i32(boss_id);
    w.write_i32(unlocked_page);
    w.write_i32(transcend_level);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(special_pages.len() as i32);
    for (&page, levels) in special_pages {
        w.write_i32(page);
        w.write_i32(levels.len() as i32);
        for &level in levels.values() {
            w.write_i32(level);
        }
    }
    w.into_bytes()
}

/// `ExAdenLabNormalSlot`.
pub fn ex_aden_lab_normal_slot(boss_id: i32, page: i32, remaining_cards: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_NORMAL_SLOT);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_i32(remaining_cards);
    w.into_bytes()
}

/// `ExAdenLabNormalPlay`.
pub fn ex_aden_lab_normal_play(boss_id: i32, page: i32, result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_NORMAL_PLAY);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExAdenLabSpecialSlot`: the drawn and the confirmed stage levels.
pub fn ex_aden_lab_special_slot(boss_id: i32, page: i32, drawn: &[i32], fixed: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_SPECIAL_SLOT);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_i32(drawn.len() as i32);
    for &level in drawn {
        w.write_i32(level);
    }
    w.write_i32(fixed.len() as i32);
    for &level in fixed {
        w.write_i32(level);
    }
    w.into_bytes()
}

/// `ExAdenLabSpecialProb`: each option's stage chances, in 0.01% points.
pub fn ex_aden_lab_special_prob(boss_id: i32, page: i32, options: &[Vec<i32>]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_SPECIAL_PROB);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_i32(options.len() as i32);
    for chances in options {
        w.write_i32(chances.len() as i32);
        for &chance in chances {
            w.write_i32(chance);
        }
    }
    w.into_bytes()
}

/// `ExAdenLabSpecialPlay`: the draw count as the "result", then each
/// option's drawn level.
pub fn ex_aden_lab_special_play(boss_id: i32, page: i32, drawn: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_SPECIAL_PLAY);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_u8(drawn.len() as u8);
    w.write_i32(drawn.len() as i32);
    for &level in drawn {
        w.write_i32(level);
    }
    w.into_bytes()
}

/// `ExAdenLabSpecialFix`.
pub fn ex_aden_lab_special_fix(boss_id: i32, page: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_SPECIAL_FIX);
    w.write_i32(boss_id);
    w.write_i32(page);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// `ExAdenLabTranscendEnchant`.
pub fn ex_aden_lab_transcend_enchant(boss_id: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_TRANSCEND_ENCHANT);
    w.write_i32(boss_id);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// `ExAdenLabTranscendAnnounce`.
pub fn ex_aden_lab_transcend_announce(name: &str, boss_id: i32, level: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_TRANSCEND_ANNOUNCE);
    w.write_sized_string(name);
    w.write_i32(boss_id);
    w.write_u8(level as u8);
    w.into_bytes()
}

/// `ExAdenLabTranscendProb`: each stage's chance, in 0.01% points.
pub fn ex_aden_lab_transcend_prob(boss_id: i32, chances: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ADENLAB_TRANSCEND_PROB);
    w.write_i32(boss_id);
    w.write_i32(chances.len() as i32);
    for &chance in chances {
        w.write_i32(chance);
    }
    w.into_bytes()
}
