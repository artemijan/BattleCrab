//! Letters from the Queen: Cruma Tower, Part 2 (10774) — port of
//! `dist/game/data/scripts/quests/Q10774_LettersFromTheQueenCrumaTowerPart2/`,
//! a [`LetterQuest`]: Queen Navari's letter sends an Ertheia of level 46–50
//! to Sylvain in Dion, who sends them on to Rombel at Cruma Tower.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10774_LettersFromTheQueenCrumaTowerPart2";

// NPCs
const SYLVAIN: i32 = 30070;
const ROMBEL: i32 = 30487;
// Items
const SOE_DION_TOWN: i32 = 39595;
const SOE_CRUMA_TOWER: i32 = 39596;

const TRY_USING_THE_TELEPORT_SCROLL_SYLVAIN_GAVE_YOU_2: i32 = 1802592;
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_52: i32 = 1802672;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10774_LettersFromTheQueenCrumaTowerPart2",
    letter: Letter {
        quest_id: 10774,
        start_soe: SOE_DION_TOWN,
        teleport: (16014, 142326, -2688),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_4",
        min_level: 46,
        max_level: 50,
        mark: Mark::Anyone,
    },
    npcs: [SYLVAIN, ROMBEL],
    scrolls: [SOE_DION_TOWN, SOE_CRUMA_TOWER],
    scroll_hint: Some((TRY_USING_THE_TELEPORT_SCROLL_SYLVAIN_GAVE_YOU_2, 8000)),
    reward_exp: 483840,
    reward_sp: 116,
    farewell: GROW_STRONGER_UNTIL_NAVARI_AT_LV_52,
    answers: Answers::PagesOnly,
};
