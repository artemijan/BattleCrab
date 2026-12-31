use crate::scripts::quests::hierarch_altar_round::{HIERARCH, HierarchAltarRound};

pub const QUEST_NAME: &str = "Q00016_TheComingDarkness";

const ALTARS: [i32; 5] = [31512, 31513, 31514, 31515, 31516];
const CRYSTAL_OF_SEAL: i32 = 7167;
const MIN_LEVEL: i32 = 62;

pub(in crate::scripts) const QUEST: HierarchAltarRound = HierarchAltarRound {
    id: 16,
    name: QUEST_NAME,
    html_dir: "quests/Q00016_TheComingDarkness",
    talk_npcs: &[HIERARCH, 31512, 31513, 31514, 31515, 31516],
    altars: &ALTARS,
    item: CRYSTAL_OF_SEAL,
    min_level: MIN_LEVEL,
    previous: crate::scripts::quests::q00017_light_and_darkness::QUEST_NAME,
    reward_exp: 1_795_524,
    reward_sp: 79,
};
