//! Letters from the Queen: Orc Barracks (10760) — port of
//! `dist/game/data/scripts/quests/Q10760_LettersFromTheQueenOrcBarracks/`, a [`LetterQuest`]: Queen
//! Navari's letter sends an Ertheia of level 30–39 to Levian in Gludin,
//! who sends them on to Piotur at the Orc Barracks with a second scroll.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::letters_from_the_queen::{Answers, QueenLetter};
use crate::scripts::quests::letter_quest::{Letter, Mark};

pub const QUEST_NAME: &str = "Q10760_LettersFromTheQueenOrcBarracks";

// NPCs
const LEVIAN: i32 = 30037;
const PIOTUR: i32 = 30597;
// Items
const SOE_GLUDIN_VILLAGE: i32 = 39486;
const SOE_ORC_BARRACKS: i32 = 39487;

const TRY_USING_THE_TELEPORT_SCROLL_TO_GO_TO_ORC_BARRACKS: i32 = 1802590;
const TRY_TALKING_TO_VORBOS_BY_THE_WELL: i32 = 1802615;

pub(in crate::scripts) const QUEST: QueenLetter = QueenLetter {
    name: QUEST_NAME,
    html_dir: "quests/Q10760_LettersFromTheQueenOrcBarracks",
    letter: Letter {
        quest_id: 10760,
        start_soe: SOE_GLUDIN_VILLAGE,
        teleport: (-79816, 150828, -3040),
        ertheia: true,
        start_sound: "Npcdialog1.serenia_quest_2",
        min_level: 30,
        max_level: 39,
        mark: Mark::Anyone,
    },
    npcs: [LEVIAN, PIOTUR],
    scrolls: [SOE_GLUDIN_VILLAGE, SOE_ORC_BARRACKS],
    scroll_hint: Some((TRY_USING_THE_TELEPORT_SCROLL_TO_GO_TO_ORC_BARRACKS, 5000)),
    reward_exp: 242760,
    reward_sp: 58,
    farewell: TRY_TALKING_TO_VORBOS_BY_THE_WELL,
    answers: Answers::Everything,
};
