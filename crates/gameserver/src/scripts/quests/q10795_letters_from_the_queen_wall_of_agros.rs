//! Letters from the Queen: Wall of Argos (10795) — port of
//! `dist/game/data/scripts/quests/Q10795_LettersFromTheQueenWallOfAgros/`,
//! the Ertheia [`LetterQuest`] at 70–75: Navari's letter sends the player to
//! High Priest Gregory in Goddard, who sends them on to the Hermit at the
//! Wall of Argos.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10795_LettersFromTheQueenWallOfAgros";

// NPCs
const GREGORY: i32 = 31279;
const HERMIT: i32 = 31616;
// Items
const SOE_GODDARD: i32 = 39584;
const SOE_WALL_OF_ARGOS: i32 = 39585;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_76: i32 = 1802677;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10795_LettersFromTheQueenWallOfAgros",
    letter: Letter {
        quest_id: 10795,
        start_soe: SOE_GODDARD,
        teleport: (147711, -53956, -2728),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_10",
        min_level: 70,
        max_level: 75,
        mark: Mark::Anyone,
    },
    npcs: [GREGORY, HERMIT],
    scrolls: [SOE_GODDARD, SOE_WALL_OF_ARGOS],
    scroll_hint: None,
    reward_exp: 1088640,
    reward_sp: 261,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_76,
    answers: Answers::PagesOnly,
};
