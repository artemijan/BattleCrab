//! Qualifications Of The Seeker (10321) — port of
//! `dist/game/data/scripts/quests/Q10321_QualificationsOfTheSeeker/`:
//! Theodore sends the player on to Shannon.

use crate::game_loop::quests::tables::POINT_THE_ARROW;
use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Finished, MaxLevel},
    Press::{AcceptWith, DoWhen, Show},
    StartRule,
    Step::{ExpSp, Finish},
    TalkPage,
    When::{Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10320_lets_go_to_the_central_square::press_and_guide;

pub const QUEST_NAME: &str = "Q10321_QualificationsOfTheSeeker";

// NPCs
const SHANNON: i32 = 32974;
const THEODORE: i32 = 32975;

const MAX_LEVEL: i32 = 20;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MaxLevel(MAX_LEVEL), "32975-01a.html"),
    (
        Finished(super::q10320_lets_go_to_the_central_square::QUEST_NAME),
        "32975-01a.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (THEODORE, Created, "32975-01.htm"),
    (THEODORE, Started, "32975-04.html"),
    (THEODORE, Completed, "32975-05.html"),
    (ANY, Created, "32974-04.html"),
    (ANY, Started, "32974-01.html"),
    (ANY, Completed, "32974-03.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32975-03.htm", AcceptWith(POINT_THE_ARROW)),
    ("32975-02.htm", Show),
    ("32974-02.html", DoWhen(Started, &[ExpSp(360, 6), Finish])),
];

pub struct Q10321QualificationsOfTheSeeker;

impl QuestScript for Q10321QualificationsOfTheSeeker {
    fn id(&self) -> i32 {
        10321
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10321_QualificationsOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[THEODORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[THEODORE, SHANNON]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        press_and_guide(ctx, BUTTONS, event, ("32975-03.htm", 11))
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
