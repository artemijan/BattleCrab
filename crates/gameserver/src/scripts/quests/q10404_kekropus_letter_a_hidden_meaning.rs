//! Kekropus' Letter: A Hidden Meaning (10404) — port of
//! `dist/game/data/scripts/quests/Q10404_KekropusLetterAHiddenMeaning/`,
//! a `LetterQuest` for the other races at 61–64: Kekropus's letter sends
//! the player to Paterson in Aden, who sends them on to Shuvann in the
//! Fields of Massacre.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10404_KekropusLetterAHiddenMeaning";

// NPCs
const PATERSON: i32 = 33864;
const SHUVANN: i32 = 33867;
// Items
const SOE_TOWN_OF_ADEN: i32 = 37116;
const SOE_FIELDS_OF_MASSACRE: i32 = 37029;

const MIN_LEVEL: i32 = 61;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_65: i32 = 1_802_570;
const FIELDS_OF_MASSACRE_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_556;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10404_KekropusLetterAHiddenMeaning",
    letter: Letter {
        quest_id: 10404,
        start_soe: SOE_TOWN_OF_ADEN,
        teleport: (147_619, 24681, -1984),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_5",
        min_level: MIN_LEVEL,
        max_level: 64,
        mark: Mark::Anyone,
    },
    npcs: [PATERSON, SHUVANN],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_ADEN, SOE_FIELDS_OF_MASSACRE],
    reward: (807_240, 193),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_65,
    good_hunting_zone: FIELDS_OF_MASSACRE_IS_A_GOOD_HUNTING_ZONE,
};
