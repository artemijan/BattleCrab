//! Reconnaissance at Dragon Valley (10800) — port of
//! `dist/game/data/scripts/quests/Q10800_ReconnaissanceAtDragonValley/`:
//! after 10799, Namo wants 200 kills in southern Dragon Valley from Ertheia
//! of 76–85, for 30 of a stone of the player's choice. F176: the start
//! button checks nothing; the port checks race, level, 10799 and state.
//! F204: `giveReward_<id>` paid 30 of any item id a hand-made bypass named;
//! the port pays only the six stones Namo offers.

use crate::scripts::ertheia_dragon_valley_hunt::ErtheiaDragonValleyHunt;

pub const QUEST_NAME: &str = "Q10800_ReconnaissanceAtDragonValley";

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
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 85;
const COUNT: &str = "KillCounts";
const SUBJUGATION: i32 = 580_011;

pub(in crate::scripts) const QUEST: ErtheiaDragonValleyHunt = ErtheiaDragonValleyHunt {
    id: 10800,
    name: QUEST_NAME,
    html_dir: "quests/Q10800_ReconnaissanceAtDragonValley",
    monsters: &MONSTERS,
    min_level: MIN_LEVEL,
    max_level: MAX_LEVEL,
    no_ertheia_page: "noErtheia.html",
    no_level_page: "no_level.html",
    previous: Some((
        crate::scripts::quests::q10799_strange_things_afoot_in_the_valley::QUEST_NAME,
        "restriction.htm",
    )),
    count_var: COUNT,
    subjugation: SUBJUGATION,
    sp: 30466,
};
