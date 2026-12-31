//! Kekropus' Letter: Belos' Whereabouts (10424) — port of
//! `dist/game/data/scripts/quests/Q10424_KekropusLetterBelosWhereabouts/`,
//! a `LetterQuest` for mages of the other races at 76–80: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Lugonnes at the
//! Ketra Orc Outpost. Only mages get it; fighters get 10419.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10424_KekropusLetterBelosWhereabouts";

// NPCs
const ANDREI: i32 = 31292;
const LUGONNES: i32 = 33852;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 37121;
const SOE_KETRA_ORC_OUTPOST: i32 = 37035;

const MIN_LEVEL: i32 = 76;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81: i32 = 1_802_573;
const KETRA_ORC_OUTPOST_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_561;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10424_KekropusLetterBelosWhereabouts",
    letter: Letter {
        quest_id: 10424,
        start_soe: SOE_TOWN_OF_GODDARD,
        teleport: (147_491, -56633, -2776),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_10",
        min_level: MIN_LEVEL,
        max_level: 80,
        mark: Mark::Mages,
    },
    npcs: [ANDREI, LUGONNES],
    ext: ["htm", "htm"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_GODDARD, SOE_KETRA_ORC_OUTPOST],
    reward: (1_277_640, 306),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81,
    good_hunting_zone: KETRA_ORC_OUTPOST_IS_A_GOOD_HUNTING_ZONE,
};
