//! Strange Things Afoot in the Valley (10799) — port of
//! `dist/game/data/scripts/quests/Q10799_StrangeThingsAfootInTheValley/`:
//! Namo wants 200 kills in northern Dragon Valley from Ertheia of 81–84,
//! for 30 of a stone of the player's choice. F176: the start button checks
//! nothing; the port checks race, level and state. F204: the start showed
//! no page, and `giveReward_<id>` paid 30 of any item id a hand-made bypass
//! named; the port shows the page and pays only the six stones Namo
//! offers.

use crate::scripts::ertheia_dragon_valley_hunt::ErtheiaDragonValleyHunt;

pub const QUEST_NAME: &str = "Q10799_StrangeThingsAfootInTheValley";

const MONSTERS: [i32; 11] = [
    23423, // Mesmer Dragon
    23424, // Gargoyle Dragon
    23425, // Black Dragon
    23427, // Sand Dragon
    23428, // Captain Dragonblood
    23429, // Minion Dragonblood
    23436, // Cave Servant Archer
    23437, // Cave Servant Warrior
    23438, // Metallic Cave Servant
    23439, // Iron Cave Servant
    23440, // Headless Knight
];
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;
const COUNT: &str = "KillCount";
const SUBJUGATION: i32 = 579_911;

pub(in crate::scripts) const QUEST: ErtheiaDragonValleyHunt = ErtheiaDragonValleyHunt {
    id: 10799,
    name: QUEST_NAME,
    html_dir: "quests/Q10799_StrangeThingsAfootInTheValley",
    monsters: &MONSTERS,
    min_level: MIN_LEVEL,
    max_level: MAX_LEVEL,
    no_ertheia_page: "33973-00.htm",
    no_level_page: "33973-09.htm",
    previous: None,
    count_var: COUNT,
    subjugation: SUBJUGATION,
    sp: 23435,
};
