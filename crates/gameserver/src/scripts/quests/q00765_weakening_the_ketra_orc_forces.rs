use crate::scripts::weakening_forces::WeakeningForces;

pub const QUEST_NAME: &str = "Q00765_WeakeningTheKetraOrcForces";

const LUGONNES: i32 = 33852;
const MONSTERS: [i32; 15] = [
    21324, 21327, 21328, 21329, 21331, 21332, 21334, 21336, 21338, 21339, 21340, 21342, 21343,
    21345, 21347,
];
const BADGE_SOLDIER: i32 = 36676;
const BADGE_GENERAL: i32 = 36677;
const GENERAL_CHANCE: f64 = 0.35;
const FOR_MAGES: bool = true;

pub(in crate::scripts) const QUEST: WeakeningForces = WeakeningForces {
    id: 765,
    name: QUEST_NAME,
    html_dir: "quests/Q00765_WeakeningTheKetraOrcForces",
    npc: LUGONNES,
    monsters: &MONSTERS,
    badges: [BADGE_SOLDIER, BADGE_GENERAL],
    general_chance: GENERAL_CHANCE,
    for_mages: FOR_MAGES,
};
