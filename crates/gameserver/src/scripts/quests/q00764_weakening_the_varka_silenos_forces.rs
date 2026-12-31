use crate::scripts::weakening_forces::WeakeningForces;

pub const QUEST_NAME: &str = "Q00764_WeakeningTheVarkaSilenosForces";

const HANSEN: i32 = 33853;
const MONSTERS: [i32; 15] = [
    21350, 21353, 21354, 21355, 21357, 21358, 21360, 21362, 21364, 21365, 21366, 21368, 21369,
    21371, 21373,
];
const BADGE_SOLDIER: i32 = 36674;
const BADGE_GENERAL: i32 = 36675;
const GENERAL_CHANCE: f64 = 0.85;
const FOR_MAGES: bool = false;

pub(in crate::scripts) const QUEST: WeakeningForces = WeakeningForces {
    id: 764,
    name: QUEST_NAME,
    html_dir: "quests/Q00764_WeakeningTheVarkaSilenosForces",
    npc: HANSEN,
    monsters: &MONSTERS,
    badges: [BADGE_SOLDIER, BADGE_GENERAL],
    general_chance: GENERAL_CHANCE,
    for_mages: FOR_MAGES,
};
