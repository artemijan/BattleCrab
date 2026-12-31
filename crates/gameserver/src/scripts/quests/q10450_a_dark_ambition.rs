//! A Dark Ambition (10450) — port of
//! `dist/game/data/scripts/quests/Q10450_ADarkAmbition/`: Mathias' worry over
//! the Noble Orcs told to Tuska, once, from 99. F176 on the start button.
//! F237: Tuska paid at a step the quest never reached.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const ELIXIR_LIFE: i32 = 30357;
const ELIXIR_MANA: i32 = 30358;
const SSR: i32 = 34609;
const BSSR: i32 = 34616;
const SOE: i32 = 37019;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "31340-07.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31340-02.htm", Show),
    ("31340-03.htm", Show),
    ("31340-04.htm", Show),
    ("33839-02.html", Show),
    ("31340-05.htm", Accept),
    (
        "33839-03.html",
        Do(
            1,
            &[
                Give(ELIXIR_LIFE, 50),
                Give(ELIXIR_MANA, 50),
                Give(SSR, 10_000),
                Give(BSSR, 10_000),
                Give(SOE, 1),
                ExpSpFrom(MIN_LEVEL, 15_436_575, 3_704),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (MATHIAS, Created, "31340-01.htm"),
    (MATHIAS, At(1), "31340-06.html"),
    (TUSKA, At(1), "33839-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10450ADarkAmbition;

impl QuestScript for Q10450ADarkAmbition {
    fn id(&self) -> i32 {
        10450
    }

    fn name(&self) -> &'static str {
        "Q10450_ADarkAmbition"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10450_ADarkAmbition"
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
