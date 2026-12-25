//! Letters from the Queen: Dragon Valley (10798) — port of
//! `dist/game/data/scripts/quests/Q10798_LettersFromTheQueenDragonValley/`,
//! the Ertheia [`LetterQuest`] at 81–84: Navari's letter sends the player to
//! Maximilian in Giran, who sends them on to Namo in Dragon Valley.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10798_LettersFromTheQueenDragonValley";

// NPCs
const MAXIMILIAN: i32 = 30120;
const NAMO: i32 = 33973;
// Items
const SOE_TOWN_OF_GIRAN: i32 = 39586;
const SOE_DRAGON_VALLEY: i32 = 39587;

const YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER: i32 = 1802678;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10798_LettersFromTheQueenDragonValley",
    letter: Letter {
        quest_id: 10798,
        start_soe: SOE_TOWN_OF_GIRAN,
        teleport: (86674, 148630, -3401),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_11",
        min_level: 81,
        max_level: 84,
        mark: Mark::Anyone,
    },
    npcs: [MAXIMILIAN, NAMO],
    scrolls: [SOE_TOWN_OF_GIRAN, SOE_DRAGON_VALLEY],
    scroll_hint: None,
    reward_exp: 1277640,
    reward_sp: 306,
    farewell: YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER,
    answers: Answers::PagesOnly,
};
