use crate::scripts::quests::hierarch_altar_round::{HIERARCH, HierarchAltarRound};

pub const QUEST_NAME: &str = "Q00017_LightAndDarkness";

const ALTARS: [i32; 4] = [31508, 31509, 31510, 31511];
const BLOOD_OF_SAINT: i32 = 7168;
const MIN_LEVEL: i32 = 61;

pub(in crate::scripts) const QUEST: HierarchAltarRound = HierarchAltarRound {
    id: 17,
    name: QUEST_NAME,
    html_dir: "quests/Q00017_LightAndDarkness",
    talk_npcs: &[HIERARCH, 31508, 31509, 31510, 31511],
    altars: &ALTARS,
    item: BLOOD_OF_SAINT,
    min_level: MIN_LEVEL,
    previous: crate::scripts::quests::q00015_sweet_whispers::QUEST_NAME,
    reward_exp: 1_469_840,
    reward_sp: 352,
};
