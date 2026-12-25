//! Letters from the Queen: Windy Hill (10755) — port of
//! `dist/game/data/scripts/quests/Q10755_LettersFromTheQueenWindyHill/`, a [`LetterQuest`]: Queen
//! Navari's letter sends an Ertheia of level 20–29 to Levian in Gludin,
//! who sends them on to Pio at Windy Hill with a second scroll.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10755_LettersFromTheQueenWindyHill";

// NPCs
const LEVIAN: i32 = 30037;
const PIO: i32 = 33963;
// Items
const SOE_GLUDIN_VILLAGE: i32 = 39491;
const SOE_WINDY_HILL: i32 = 39492;

const TRY_USING_THE_TELEPORT_SCROLL_LEVIAN_GAVE_YOU: i32 = 1802587;
const GROW_STRONGER_HERE_UNTIL_THE_NEXT_LETTER_AT_LV_30: i32 = 1802670;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10755_LettersFromTheQueenWindyHill",
    letter: Letter {
        quest_id: 10755,
        start_soe: SOE_GLUDIN_VILLAGE,
        teleport: (-79816, 150828, -3040),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_1",
        min_level: 20,
        max_level: 29,
        mark: Mark::Anyone,
    },
    npcs: [LEVIAN, PIO],
    scrolls: [SOE_GLUDIN_VILLAGE, SOE_WINDY_HILL],
    scroll_hint: Some((TRY_USING_THE_TELEPORT_SCROLL_LEVIAN_GAVE_YOU, 5000)),
    reward_exp: 120960,
    reward_sp: 29,
    farewell: GROW_STRONGER_HERE_UNTIL_THE_NEXT_LETTER_AT_LV_30,
    answers: Answers::Everything,
};
