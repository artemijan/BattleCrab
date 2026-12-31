//! An Impending Threat (10445) — port of
//! `dist/game/data/scripts/quests/Q10445_AnImpendingThreat/`: Mathias' letter
//! to Tuska and the patrol's badge to Bruener, once, from 97. F176 on the
//! start button.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::MinLevel,
    Press::{AcceptWith, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, Give, SetCond, Take},
    TalkPage,
    When::{At, Completed, Created},
};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const BRUENER: i32 = 33840;
const LETTER: i32 = 36681;
const BADGE: i32 = 36685;
const ELIXIR_LIFE: i32 = 30357;
const ELIXIR_MANA: i32 = 30358;
const SSR: i32 = 34609;
const BSSR: i32 = 34616;
const SOE: i32 = 37017;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "31340-06.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31340-02.htm", Show),
    ("31340-03.htm", Show),
    ("33839-02.html", Show),
    ("31340-04.htm", AcceptWith(&[Give(LETTER, 1)])),
    (
        "33839-03.html",
        Do(1, &[SetCond(2), Take(LETTER, 1), Give(BADGE, 1)]),
    ),
    (
        "33840-02.html",
        Do(
            2,
            &[
                Give(ELIXIR_LIFE, 50),
                Give(ELIXIR_MANA, 50),
                Give(SSR, 10_000),
                Give(BSSR, 10_000),
                Give(SOE, 1),
                ExpSpFrom(MIN_LEVEL, 100_506_183, 241_212),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (MATHIAS, Created, "31340-01.htm"),
    (MATHIAS, At(1), "31340-05.html"),
    (MATHIAS, Completed, ALREADY_COMPLETED),
    (TUSKA, At(1), "33839-01.html"),
    (TUSKA, At(2), "33839-04.html"),
    (BRUENER, At(2), "33840-01.html"),
];

pub struct Q10445AnImpendingThreat;

impl QuestScript for Q10445AnImpendingThreat {
    fn id(&self) -> i32 {
        10445
    }

    fn name(&self) -> &'static str {
        "Q10445_AnImpendingThreat"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10445_AnImpendingThreat"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, TUSKA, BRUENER]
    }

    fn quest_items(&self) -> &[i32] {
        &[LETTER, BADGE]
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
