//! Letters from the Queen: Forsaken Plains (10782) — port of
//! `dist/game/data/scripts/quests/Q10782_LettersFromTheQueenForsakenPlains/`,
//! the Ertheia [`LetterQuest`] at 56–60: Navari's letter sends the player
//! to Orven in Aden, who sends them on to Novian in the Forsaken Plains.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10782_LettersFromTheQueenForsakenPlains";

// NPCs
const ORVEN: i32 = 30857;
const NOVIAN: i32 = 33866;
// Items
const SOE_ADEN: i32 = 39576;
const SOE_FORSAKEN_PLAINS: i32 = 39577;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_61: i32 = 1802674;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10782_LettersFromTheQueenForsakenPlains",
    letter: Letter {
        quest_id: 10782,
        start_soe: SOE_ADEN,
        teleport: (147446, 22761, -1984),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_6",
        min_level: 56,
        max_level: 60,
        mark: Mark::Anyone,
    },
    npcs: [ORVEN, NOVIAN],
    scrolls: [SOE_ADEN, SOE_FORSAKEN_PLAINS],
    scroll_hint: None,
    reward_exp: 731010,
    reward_sp: 175,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_61,
    answers: Answers::PagesOnly,
};
