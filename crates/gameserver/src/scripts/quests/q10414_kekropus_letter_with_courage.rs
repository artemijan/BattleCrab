//! Kekropus' Letter: With Courage (10414) — port of
//! `dist/game/data/scripts/quests/Q10414_KekropusLetterWithCourage/`,
//! a `LetterQuest` for fighters of the other races at 70–75: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Janitt at the Wall
//! of Argos. Only fighters get it; mages get 10415.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10414_KekropusLetterWithCourage";

// NPCs
const ANDREI: i32 = 31292;
const JANITT: i32 = 33851;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 37119;
const SOE_WALL_OF_ARGOS: i32 = 37032;

const MIN_LEVEL: i32 = 70;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_76: i32 = 1_802_572;
const WALL_OF_ARGOS_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_559;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10414_KekropusLetterWithCourage",
    letter: Letter {
        quest_id: 10414,
        start_soe: SOE_TOWN_OF_GODDARD,
        teleport: (147_491, -56633, -2776),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_8",
        min_level: MIN_LEVEL,
        max_level: 75,
        mark: Mark::Fighters,
    },
    npcs: [ANDREI, JANITT],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_GODDARD, SOE_WALL_OF_ARGOS],
    reward: (1_088_640, 261),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_76,
    good_hunting_zone: WALL_OF_ARGOS_IS_A_GOOD_HUNTING_ZONE,
};
