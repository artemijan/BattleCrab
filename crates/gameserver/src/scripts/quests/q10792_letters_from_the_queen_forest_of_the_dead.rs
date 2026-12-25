//! Letters from the Queen: Forest of the Dead (10792) — port of
//! `dist/game/data/scripts/quests/Q10792_LettersFromTheQueenForestOfTheDead/`,
//! the Ertheia [`LetterQuest`] for mages at 65–69: Navari's letter sends the
//! player to Innocentin in Rune, who sends them on to Hatuba in the Forest of
//! the Dead. Fighters get 10789. F194: a wrong-step button showed its page
//! without doing anything; the port shows nothing, as 10789 does.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10792_LettersFromTheQueenForestOfTheDead";

// NPCs
const INNOCENTIN: i32 = 31328;
const HATUBA: i32 = 33849;
// Items
const SOE_RUNE: i32 = 39582;
const SOE_FOREST_OF_DEAD: i32 = 39583;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_70: i32 = 1802676;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10792_LettersFromTheQueenForestOfTheDead",
    letter: Letter {
        quest_id: 10792,
        start_soe: SOE_RUNE,
        teleport: (36563, -49178, -1128),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_8",
        min_level: 65,
        max_level: 69,
        mark: Mark::Mages,
    },
    npcs: [INNOCENTIN, HATUBA],
    scrolls: [SOE_RUNE, SOE_FOREST_OF_DEAD],
    scroll_hint: None,
    reward_exp: 942690,
    reward_sp: 226,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_70,
    answers: Answers::PagesOnly,
};
