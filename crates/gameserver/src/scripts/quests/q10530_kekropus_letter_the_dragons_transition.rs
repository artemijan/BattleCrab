//! Kekropus' Letter: The Dragon's Transition (10530) — port of
//! `dist/game/data/scripts/quests/Q10530_KekropusLetterTheDragonsTransition/`,
//! a `LetterQuest` for the other races at 81–84: Kekropus's letter sends
//! the player to Jeronin in Giran, who sends them on to Namo in Dragon
//! Valley. Java's hint on the way names the Den of Evil; the client has no
//! Dragon Valley line for it, so it is kept.

use crate::scripts::kekropus_letters::KekropusLetter;
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10530_KekropusLetterTheDragonsTransition";

// NPCs
const JERONIN: i32 = 30121;
const NAMO: i32 = 33973;
// Items
const SOE_TOWN_OF_GIRAN: i32 = 46733;
const SOE_DRAGON_VALLEY: i32 = 46734;

const MIN_LEVEL: i32 = 81;
const YOU_HAVE_COMPLETED_ALL_OF_KEKROPUS_LETTER: i32 = 1_802_574;
const DEN_OF_EVIL_IS_A_GOOD_HUNTING_ZONE: i32 = 1_802_562;

pub(in crate::scripts) const QUEST: KekropusLetter = KekropusLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10530_KekropusLetterTheDragonsTransition",
    letter: Letter {
        quest_id: 10530,
        start_soe: SOE_TOWN_OF_GIRAN,
        teleport: (84015, 147_219, -3395),
        ertheia: false,
        start_sound: "Npcdialog1.kekrops_quest_15",
        min_level: MIN_LEVEL,
        max_level: 84,
        mark: Mark::Anyone,
    },
    npcs: [JERONIN, NAMO],
    ext: ["htm", "html"],
    reward_page: "03",
    scrolls: [SOE_TOWN_OF_GIRAN, SOE_DRAGON_VALLEY],
    reward: (1_533_168, 306),
    reward_level: MIN_LEVEL,
    farewell: YOU_HAVE_COMPLETED_ALL_OF_KEKROPUS_LETTER,
    good_hunting_zone: DEN_OF_EVIL_IS_A_GOOD_HUNTING_ZONE,
};
