//! Odd Happenings at Dragon Valley (10531) — port of
//! `dist/game/data/scripts/quests/Q10531_OddHappeningsAtDragonValley/`: Namo
//! wants 200 kills in northern Dragon Valley from players of 81–84. F176:
//! the start button checks nothing; the port checks level and state. F204:
//! Java's list has the level-50 Headless Knight (20146) where the valley's
//! (23440) belongs; the port counts the valley's.

use crate::scripts::dragon_valley_hunt::DragonValleyHunt;

pub const QUEST_NAME: &str = "Q10531_OddHappeningsAtDragonValley";

const MONSTERS: [i32; 12] = [
    23423, // Mesmer Dragon
    23424, // Gargoyle Dragon
    23425, // Black Dragon
    23426, // Emerald Dragon
    23427, // Sand Dragon
    23428, // Dragonblood Captain
    23429, // Dragonblood Minion
    23436, // Cave Servant Archer
    23437, // Cave Servant Warrior
    23438, // Metallic Cave Servant
    23439, // Iron Cave Servant
    23440, // Headless Knight
];
const SUBJUGATION: i32 = 553_111;

pub(in crate::scripts) const QUEST: DragonValleyHunt = DragonValleyHunt {
    id: 10531,
    name: QUEST_NAME,
    html_dir: "quests/Q10531_OddHappeningsAtDragonValley",
    monsters: &MONSTERS,
    subjugation: SUBJUGATION,
    sp: 23435,
};
