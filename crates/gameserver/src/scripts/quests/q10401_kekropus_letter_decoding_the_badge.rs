//! Kekropus' Letter: Decoding the Badge (10401) — port of
//! `dist/game/data/scripts/quests/Q10401_KekropusLetterDecodingTheBadge/`,
//! a `LetterQuest` for the other races at 56–60: Kekropus's letter sends
//! the player to Paterson in Aden, who sends them on to Eblune in the
//! Forsaken Plains.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10401_KekropusLetterDecodingTheBadge";

// NPCs
const PATERSON: i32 = 33864;
const EBLUNE: i32 = 33865;
// Items
const SOE_TOWN_OF_ADEN: i32 = 37115;
const SOE_FORSAKEN_PLAINS: i32 = 37028;

const MIN_LEVEL: i32 = 56;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_61: i32 = 1_802_569;
const FORSAKEN_PLAINS_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_555;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10401_KekropusLetterDecodingTheBadge",
    letter: Letter {
        quest_id: 10401,
        start_soe: SOE_TOWN_OF_ADEN,
        teleport: (147_540, 24661, -1984),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_4",
        min_level: MIN_LEVEL,
        max_level: 60,
        mark: Mark::Anyone,
    },
    npcs: [PATERSON, EBLUNE],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_ADEN, SOE_FORSAKEN_PLAINS],
    reward: (731_010, 175),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_61,
    good_hunting_zone: FORSAKEN_PLAINS_IS_A_GOOD_HUNTING_ZONE,
};
