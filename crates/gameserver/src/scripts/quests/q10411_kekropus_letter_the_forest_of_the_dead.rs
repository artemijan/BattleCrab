//! Kekropus' Letter: The Forest of the Dead (10411) — port of
//! `dist/game/data/scripts/quests/Q10411_KekropusLetterTheForestOfTheDead/`,
//! a `LetterQuest` for mages of the other races at 65–69: Kekropus's letter sends
//! the player to Mathias in Rune, who sends them on to Hatuba in the
//! Forest of the Dead. Only mages get it; fighters get 10408.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10411_KekropusLetterTheForestOfTheDead";

// NPCs
const MATHIAS: i32 = 31340;
const HATUBA: i32 = 33849;
// Items
const SOE_TOWN_OF_RUNE: i32 = 37118;
const SOE_FOREST_OF_THE_DEAD: i32 = 37031;

const MIN_LEVEL: i32 = 65;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70: i32 = 1_802_571;
const FOREST_OF_THE_DEAD_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_558;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10411_KekropusLetterTheForestOfTheDead",
    letter: Letter {
        quest_id: 10411,
        start_soe: SOE_TOWN_OF_RUNE,
        teleport: (42682, -47986, -792),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_7",
        min_level: MIN_LEVEL,
        max_level: 69,
        mark: Mark::Mages,
    },
    npcs: [MATHIAS, HATUBA],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_RUNE, SOE_FOREST_OF_THE_DEAD],
    reward: (942_690, 226),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70,
    good_hunting_zone: FOREST_OF_THE_DEAD_IS_A_GOOD_HUNTING_ZONE,
};
