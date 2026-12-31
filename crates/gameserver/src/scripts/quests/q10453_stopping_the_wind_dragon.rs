//! Stopping The Wind Dragon (10453) — port of
//! `dist/game/data/scripts/quests/Q10453_StoppingTheWindDragon/`: Lindvior's
//! death for Jenna, for the one who strikes last, once, from 95. F176 on the
//! start button. F237: the pay was there for the button alone.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const JENNA: i32 = 33872;
const LINDVIOR: i32 = 29240;
const LINDVIOR_SLAYERS_HELMET: i32 = 37497;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "adens_wizard_jenna_q10453_0.html")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("adens_wizard_jenna_q10453_2.html", Accept),
    (
        "adens_wizard_jenna_q10453_5.html",
        Do(
            2,
            &[
                ExpSp(2_147_483_500, 37_047_780),
                Give(LINDVIOR_SLAYERS_HELMET, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "adens_wizard_jenna_q10453_1.htm"),
    (ANY, At(1), "adens_wizard_jenna_q10453_3.html"),
    (ANY, At(2), "adens_wizard_jenna_q10453_4.html"),
    (ANY, Completed, "adens_wizard_jenna_q10453_6.html"),
];

pub struct Q10453StoppingTheWindDragon;

impl QuestScript for Q10453StoppingTheWindDragon {
    fn id(&self) -> i32 {
        10453
    }

    fn name(&self) -> &'static str {
        "Q10453_StoppingTheWindDragon"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10453_StoppingTheWindDragon"
    }

    fn start_npcs(&self) -> &[i32] {
        &[JENNA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[JENNA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[LINDVIOR]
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
        kills::advance(ctx, 1);
    }
}
