//! Reporting the Status of the Windmill Hill (10334) — port of
//! `dist/game/data/scripts/quests/Q10334_ReportingTheStatusOfTheWindmillHill/`:
//! Schunain sends the report back to Bathis.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Finished, Levels, NotRace},
    Press::{AcceptWith, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, SetCondQuietly},
    TalkPage,
    When::{Completed, Created, Started},
};

pub const QUEST_NAME: &str = "Q10334_ReportingTheStatusOfTheWindmillHill";

// NPCs
const SCHUNAIN: i32 = 33508;
const BATHIS: i32 = 30332;

const MIN_LEVEL: i32 = 22;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33508-07.html"),
    (
        Finished(super::q10333_disappeared_sakum::QUEST_NAME),
        "33508-06.html",
    ),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33508-06.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33508-02.htm", Show),
    ("30332-02.html", Show),
    // arrow hack
    (
        "33508-03.html",
        AcceptWith(&[SetCondQuietly(2), SetCondQuietly(1)]),
    ),
    ("30332-03.html", Do(1, &[ExpSp(200_000, 48), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SCHUNAIN, Created, "33508-01.htm"),
    (SCHUNAIN, Started, "33508-04.html"),
    (SCHUNAIN, Completed, "33508-05.html"),
    (ANY, Started, "30332-01.html"),
    (ANY, Completed, "30332-04.html"),
];

pub struct Q10334ReportingTheStatusOfTheWindmillHill;

impl QuestScript for Q10334ReportingTheStatusOfTheWindmillHill {
    fn id(&self) -> i32 {
        10334
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10334_ReportingTheStatusOfTheWindmillHill"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SCHUNAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SCHUNAIN, BATHIS]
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
