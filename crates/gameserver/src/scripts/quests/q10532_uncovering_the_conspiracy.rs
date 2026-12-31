//! Uncovering the Conspiracy (10532) — port of
//! `dist/game/data/scripts/quests/Q10532_UncoveringTheConspiracy/`: Namo
//! wants 200 kills in southern Dragon Valley from players of 81–84. F176:
//! the start button checks nothing; the port checks level and state. F204:
//! Java's list has the northern Emerald Dragon (23426) where its comment
//! names the Vampiric Drake (23433); the port counts the drake.

use crate::scripts::dragon_valley_hunt::DragonValleyHunt;

pub const QUEST_NAME: &str = "Q10532_UncoveringTheConspiracy";

const MONSTERS: [i32; 8] = [
    23430, // Prey Drake
    23431, // Beast Drake
    23432, // Dust Drake
    23433, // Vampiric Drake
    23441, // Bloody Grave Warrior
    23442, // Dark Grave Warrior
    23443, // Dark Grave Wizard
    23444, // Dark Grave Knight
];
const SUBJUGATION: i32 = 553_211;

pub(in crate::scripts) const QUEST: DragonValleyHunt = DragonValleyHunt {
    id: 10532,
    name: QUEST_NAME,
    html_dir: "quests/Q10532_UncoveringTheConspiracy",
    monsters: &MONSTERS,
    subjugation: SUBJUGATION,
    sp: 30466,
};
