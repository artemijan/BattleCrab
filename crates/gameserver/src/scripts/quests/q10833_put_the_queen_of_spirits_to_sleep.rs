//! Put The Queen Of Spirits To Sleep (10833) — port of
//! `dist/game/data/scripts/quests/Q10833_PutTheQueenOfSpiritsToSleep/`:
//! Isabella, the queen of the spirits, put to sleep for Ferin, once, from 102
//! after "Energy of Sadness and Anger", for those the Unworldly Visitors
//! trust. F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;

const FERIN: i32 = 34054;
const ISABELLA: i32 = 26131;
const ISABELLAS_EVIL_THOUGHTS: i32 = 45839;
const SOE: i32 = 46158;
const ELCYUM_CRYSTAL: i32 = 36514;
const GIANTS_CODEX: i32 = 46152;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34054-00.htm"),
    (Finished("Q10832_EnergyOfSadnessAndAnger"), "34054-00.htm"),
    (FactionLevel(Faction::UnworldlyVisitors, 6), "34054-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34054-02.htm", Show),
    ("34054-03.htm", Show),
    ("34054-04.htm", Accept),
    (
        "34054-07.html",
        Do(
            2,
            &[
                Give(GIANTS_CODEX, 1),
                Give(ELCYUM_CRYSTAL, 1),
                Give(SOE, 1),
                ExpSp(22_221_427_950, 22_221_360),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34054-01.htm"),
    (ANY, At(1), "34054-05.html"),
    (ANY, At(2), "34054-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10833PutTheQueenOfSpiritsToSleep;

impl QuestScript for Q10833PutTheQueenOfSpiritsToSleep {
    fn id(&self) -> i32 {
        10833
    }

    fn name(&self) -> &'static str {
        "Q10833_PutTheQueenOfSpiritsToSleep"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10833_PutTheQueenOfSpiritsToSleep"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ISABELLA]
    }

    fn quest_items(&self) -> &[i32] {
        &[ISABELLAS_EVIL_THOUGHTS]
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

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) {
            ctx.give_items(ISABELLAS_EVIL_THOUGHTS, 1);
            ctx.set_cond(2, true);
        }
    }
}
