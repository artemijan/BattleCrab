//! In Search Of The Cause (10829) — port of
//! `dist/game/data/scripts/quests/Q10829_InSearchOfTheCause/`: Seresin's
//! question about the Garden of Spirits, carried past Belas and Ferin to
//! Cyphona, once, from 100. F176 on the start button. F237: the last button
//! paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCond},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const SERESIN: i32 = 30657;
const BELAS: i32 = 34056;
const FERIN: i32 = 34054;
const CYPHONIA: i32 = 34055;
const MIN_LEVEL: i32 = 100;
const SOE: i32 = 46158;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30657-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30657-02.htm", Show),
    ("30657-03.htm", Show),
    ("34054-02.html", Show),
    ("30657-04.htm", Accept),
    ("34054-03.html", Do(2, &[SetCond(4)])),
    (
        "34055-03.html",
        Do(4, &[Give(SOE, 1), ExpSp(55_369_440, 132_885), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SERESIN, Created, "30657-01.htm"),
    (SERESIN, At(1), "30657-05.html"),
    (BELAS, At(2), "34056-01.html"),
    (BELAS, At(4), "34056-02.html"),
    (FERIN, At(2), "34054-01.html"),
    (FERIN, At(4), "34054-04.html"),
    (CYPHONIA, At(2), "34055-01.html"),
    (CYPHONIA, At(4), "34055-02.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10829InSearchOfTheCause;

impl QuestScript for Q10829InSearchOfTheCause {
    fn id(&self) -> i32 {
        10829
    }

    fn name(&self) -> &'static str {
        "Q10829_InSearchOfTheCause"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10829_InSearchOfTheCause"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SERESIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SERESIN, BELAS, FERIN, CYPHONIA]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[BELAS]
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

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
