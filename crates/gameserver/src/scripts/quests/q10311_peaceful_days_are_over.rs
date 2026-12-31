//! Peaceful Days Are Over (10311) — port of
//! `dist/game/data/scripts/quests/Q10311_PeacefulDaysAreOver/`: Selina sends
//! the player to ask Slaski about Magmeld. F216.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{AdenaExact, ExpSp, Finish},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::scripts::quests::q10312_abandoned_gods_creature::QUEST_NAME as GODS_CREATURE;

pub const QUEST_NAME: &str = "Q10311_PeacefulDaysAreOver";

const SELINA: i32 = 33032;
const SLASKI: i32 = 32893;
const MIN_LEVEL: i32 = 90;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33032-00.htm"),
    (Finished(GODS_CREATURE), "33032-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33032-02.htm", Show),
    ("33032-03.htm", Show),
    ("32893-02.html", Show),
    ("32893-03.html", Show),
    ("32893-04.html", Show),
    ("33032-04.htm", Accept),
    (
        "32893-05.html",
        Do(1, &[AdenaExact(489_220), ExpSp(7_168_395, 1_720), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SELINA, Created, "33032-01.htm"),
    (SELINA, Started, "33032-05.html"),
    (SELINA, Completed, "Complete.html"),
    (SLASKI, At(1), "32893-01.html"),
    (SLASKI, Completed, "32893-00.html"),
];

pub struct Q10311PeacefulDaysAreOver;

impl QuestScript for Q10311PeacefulDaysAreOver {
    fn id(&self) -> i32 {
        10311
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10311_PeacefulDaysAreOver"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SELINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SELINA, SLASKI]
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
