//! Letters from the Queen: Sea of Spores (10779) — port of
//! `dist/game/data/scripts/quests/Q10779_LettersFromTheQueenSeaOfSpores/`,
//! the Ertheia [`LetterQuest`] at 52–57: Navari's letter sends the player
//! to Holint in Oren, who sends them on to Andy in the Sea of Spores.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10779_LettersFromTheQueenSeaOfSpores";

// NPCs
const HOLINT: i32 = 30191;
const ANDY: i32 = 33845;
// Items
const SOE_OREN: i32 = 39574;
const SOE_SEA_OF_SPORES: i32 = 39575;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_58: i32 = 1802673;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10779_LettersFromTheQueenSeaOfSpores",
    letter: Letter {
        quest_id: 10779,
        start_soe: SOE_OREN,
        teleport: (83633, 53064, -1456),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_5",
        min_level: 52,
        max_level: 57,
        mark: Mark::Anyone,
    },
    npcs: [HOLINT, ANDY],
    scrolls: [SOE_OREN, SOE_SEA_OF_SPORES],
    scroll_hint: None,
    reward_exp: 635250,
    reward_sp: 152,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_58,
    answers: Answers::PagesOnly,
};
