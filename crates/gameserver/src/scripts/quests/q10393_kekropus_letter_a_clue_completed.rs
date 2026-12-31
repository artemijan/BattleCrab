//! Kekropus' Letter: A Clue Completed (10393) — port of
//! `dist/game/data/scripts/quests/Q10393_KekropusLetterAClueCompleted/`, a
//! `LetterQuest` for the other races at 46–51: Kekropus's letter sends
//! the player to Fluter in Oren, who sends them on to Kelios in the Outlaw
//! Forest.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10393_KekropusLetterAClueCompleted";

// NPCs
const FLUTER: i32 = 30677;
const KELIOS: i32 = 33862;
// Items
const SOE_TOWN_OF_OREN: i32 = 37113;
const SOE_OUTLAW_FOREST: i32 = 37026;

const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_52: i32 = 1_802_567;
const OUTLAW_FOREST_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_553;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10393_KekropusLetterAClueCompleted",
    letter: Letter {
        quest_id: 10393,
        start_soe: SOE_TOWN_OF_OREN,
        teleport: (83676, 55510, -1512),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_2",
        min_level: 46,
        max_level: 51,
        mark: Mark::Anyone,
    },
    npcs: [FLUTER, KELIOS],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_OREN, SOE_OUTLAW_FOREST],
    reward: (483_840, 116),
    // Java checks no level here.
    reward_level: 1,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_52,
    good_hunting_zone: OUTLAW_FOREST_IS_A_GOOD_HUNTING_ZONE,
};
