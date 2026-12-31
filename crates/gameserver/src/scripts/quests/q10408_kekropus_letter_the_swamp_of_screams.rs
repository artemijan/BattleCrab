//! Kekropus' Letter: The Swamp of Screams (10408) — port of
//! `dist/game/data/scripts/quests/Q10408_KekropusLetterTheSwampOfScreams/`,
//! a `LetterQuest` for fighters of the other races at 65–69: Kekropus's letter sends
//! the player to Mathias in Rune, who sends them on to Dokara in the
//! Swamp of Screams. Only fighters get it; mages get 10411.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10408_KekropusLetterTheSwampOfScreams";

// NPCs
const MATHIAS: i32 = 31340;
const DOKARA: i32 = 33847;
// Items
const SOE_TOWN_OF_RUNE: i32 = 37117;
const SOE_SWAMP_OF_SCREAMS: i32 = 37030;

const MIN_LEVEL: i32 = 65;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70: i32 = 1_802_571;
const SWAMP_OF_SCREAMS_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_557;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10408_KekropusLetterTheSwampOfScreams",
    letter: Letter {
        quest_id: 10408,
        start_soe: SOE_TOWN_OF_RUNE,
        teleport: (42682, -47986, -792),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_6",
        min_level: MIN_LEVEL,
        max_level: 69,
        mark: Mark::Fighters,
    },
    npcs: [MATHIAS, DOKARA],
    ext: ["html", "html"],
    reward_page: "02",
    scrolls: [SOE_TOWN_OF_RUNE, SOE_SWAMP_OF_SCREAMS],
    reward: (942_690, 226),
    reward_level: MIN_LEVEL,
    farewell: GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70,
    good_hunting_zone: SWAMP_OF_SCREAMS_IS_A_GOOD_HUNTING_ZONE,
};
