//! Kekropus' Letter: Kampf's Whereabouts (10419) — port of
//! `dist/game/data/scripts/quests/Q10419_KekropusLetterKampfsWhereabouts/`,
//! a `LetterQuest` for fighters of the other races at 76–80: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Hansen at the
//! Varka Silenos Barracks. Only fighters get it; mages get 10424.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10419_KekropusLetterKampfsWhereabouts";

// NPCs
const ANDREI: i32 = 31292;
const HANSEN: i32 = 33853;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 37121;
const SOE_VARKA_SILENOS_BARRACKS: i32 = 37034;

const MIN_LEVEL: i32 = 76;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81: i32 = 1_802_573;
const VARKA_SILENOS_BARRACKS_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_560;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10419_KekropusLetterKampfsWhereabouts",
    letter: Letter {
        quest_id: 10419,
        start_soe: SOE_TOWN_OF_GODDARD,
        teleport: (147_491, -56633, -2776),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_9",
        min_level: MIN_LEVEL,
        max_level: 80,
        mark: Mark::Fighters,
    },
    npcs: [ANDREI, HANSEN],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_GODDARD, SOE_VARKA_SILENOS_BARRACKS],
    reward: (1_277_640, 306),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81,
    good_hunting_zone: VARKA_SILENOS_BARRACKS_IS_A_GOOD_HUNTING_ZONE,
};
