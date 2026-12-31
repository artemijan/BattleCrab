//! Kekropus' Letter: A Suspicious Badge (10397) — port of
//! `dist/game/data/scripts/quests/Q10397_KekropusLetterASuspiciousBadge/`,
//! a `LetterQuest` for the other races at 52–57: Kekropus's letter sends
//! the player to Mouen in Oren, who sends them on to Andy in the Sea of
//! Spores.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10397_KekropusLetterASuspiciousBadge";

// NPCs
const MOUEN: i32 = 30196;
const ANDY: i32 = 33845;
// Items
const SOE_TOWN_OF_OREN: i32 = 37114;
const SOE_SEA_OF_SPORES: i32 = 37027;

const MIN_LEVEL: i32 = 52;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_58: i32 = 1_802_568;
const SEA_OF_SPORES_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_554;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10397_KekropusLetterASuspiciousBadge",
    letter: Letter {
        quest_id: 10397,
        start_soe: SOE_TOWN_OF_OREN,
        teleport: (81013, 56413, -1552),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_3",
        min_level: MIN_LEVEL,
        max_level: 57,
        mark: Mark::Anyone,
    },
    npcs: [MOUEN, ANDY],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_OREN, SOE_SEA_OF_SPORES],
    reward: (635_250, 152),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_58,
    good_hunting_zone: SEA_OF_SPORES_IS_A_GOOD_HUNTING_ZONE,
};
