//! Letters from the Queen: Swamp of Screams (10789) — port of
//! `dist/game/data/scripts/quests/Q10789_LettersFromTheQueenSwampOfScreams/`,
//! the Ertheia [`LetterQuest`] for fighters at 65–69: Navari's letter sends
//! the player to Innocentin in Rune, who sends them on to Dokara in the
//! Swamp of Screams. Mages get 10792.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10789_LettersFromTheQueenSwampOfScreams";

// NPCs
const INNOCENTIN: i32 = 31328;
const DOKARA: i32 = 33847;
// Items
const SOE_RUNE: i32 = 39580;
const SOE_SWAMP_OF_SCREAMS: i32 = 39581;

const GROW_STRONGER_UNTIL_NAVARI_AT_LV_70: i32 = 1802676;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10789_LettersFromTheQueenSwampOfScreams",
    letter: Letter {
        quest_id: 10789,
        start_soe: SOE_RUNE,
        teleport: (36563, -49178, -1128),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_9",
        min_level: 65,
        max_level: 69,
        mark: Mark::Fighters,
    },
    npcs: [INNOCENTIN, DOKARA],
    scrolls: [SOE_RUNE, SOE_SWAMP_OF_SCREAMS],
    scroll_hint: None,
    reward_exp: 942690,
    reward_sp: 226,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_70,
    answers: Answers::PagesOnly,
};
