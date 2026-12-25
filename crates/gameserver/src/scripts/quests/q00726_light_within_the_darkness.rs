//! Light Within The Darkness (726) — port of
//! `dist/game/data/scripts/quests/Q00726_LightWithinTheDarkness/`: A
//! fortress's prison emptied for its warden, who forgives a kill for it, from
//! 85. F176 on the start button, which also asks for the fortress now (F260).

use crate::scripts::ai::others::fortress_services::owns_fort_of_npc;
use crate::scripts::within_the_darkness::WithinTheDarkness;

const NPCS: [i32; 21] = [
    35666, 35698, 35735, 35767, 35804, 35835, 35867, 35904, 35936, 35974, 36011, 36043, 36081,
    36118, 36149, 36181, 36219, 36257, 36294, 36326, 36364,
];
const MIN_LEVEL: i32 = 85;

pub(in crate::scripts) const QUEST: WithinTheDarkness = WithinTheDarkness {
    id: 726,
    name: "Q00726_LightWithinTheDarkness",
    html_dir: "quests/Q00726_LightWithinTheDarkness",
    wardens: &NPCS,
    min_level: MIN_LEVEL,
    holds: owns_fort_of_npc,
    epaulettes: 200,
};
