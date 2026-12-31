//! The Annihilated Plains - 1 (10442) — port of
//! `dist/game/data/scripts/quests/Q10442_TheAnnihilatedPlains1/`: Mathias'
//! word carried to Tuska in the Raiders' land, once, from 99. F176 on the
//! start button.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish},
    TalkPage,
    When::{At, Completed, Created},
};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "31340-06.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31340-02.htm", Show),
    ("31340-03.htm", Show),
    ("31340-04.htm", Accept),
    (
        "33839-02.html",
        Do(1, &[ExpSpFrom(MIN_LEVEL, 15_436_575, 3_704), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (MATHIAS, Created, "31340-01.htm"),
    (MATHIAS, At(1), "31340-05.html"),
    (MATHIAS, Completed, ALREADY_COMPLETED),
    (TUSKA, At(1), "33839-01.html"),
];

pub struct Q10442TheAnnihilatedPlains1;

impl QuestScript for Q10442TheAnnihilatedPlains1 {
    fn id(&self) -> i32 {
        10442
    }

    fn name(&self) -> &'static str {
        "Q10442_TheAnnihilatedPlains1"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10442_TheAnnihilatedPlains1"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, TUSKA]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
