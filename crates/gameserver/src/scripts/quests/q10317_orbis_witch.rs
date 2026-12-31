//! Orbis' Witch (10317) — port of
//! `dist/game/data/scripts/quests/Q10317_OrbisWitch/`: Opera sends the player
//! to Lydia in the Orbis Temple. F217.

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
use crate::scripts::quests::q10316_undecaying_memory_of_the_past::QUEST_NAME as MEMORY_OF_THE_PAST;

pub const QUEST_NAME: &str = "Q10317_OrbisWitch";

const OPERA: i32 = 32946;
const LYDIA: i32 = 32892;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32946-09.html"),
    (Finished(MEMORY_OF_THE_PAST), "32946-09.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32946-02.html", Show),
    ("32946-03.html", Show),
    ("32946-04.html", Show),
    ("32946-05.htm", Show),
    ("32946-06.htm", Accept),
    (
        "32892-02.html",
        Do(1, &[AdenaExact(506_760), ExpSp(7_412_805, 1_779), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (OPERA, Created, "32946-01.htm"),
    (OPERA, Started, "32946-07.html"),
    (OPERA, Completed, "32946-08.html"),
    (LYDIA, At(1), "32892-01.html"),
];

pub struct Q10317OrbisWitch;

impl QuestScript for Q10317OrbisWitch {
    fn id(&self) -> i32 {
        10317
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10317_OrbisWitch"
    }
    fn start_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OPERA, LYDIA]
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
