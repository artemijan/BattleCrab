//! Divided Sakum, Kanilov (10336) — port of
//! `dist/game/data/scripts/quests/Q10336_DividedSakumKanilov/`: Zenath wants
//! Kanilov dead; back with Zenath the player gets Sakum's Sketch for the
//! Adventurers' Guildsman, who pays.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCondQuietly},
    TalkPage, TalkSteps,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10336_DividedSakumKanilov";

// NPCs
const ZENATH: i32 = 33509;
const ADVENTURE_GUILDSMAN: i32 = 31795;
const KANILOV: i32 = 27451;
// Items
const SAKUM_SKETCH: i32 = 17584;

const MIN_LEVEL: i32 = 27;
const MAX_LEVEL: i32 = 40;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "33509-08.html"),
    (
        Finished(super::q10335_request_to_find_sakum::QUEST_NAME),
        "33509-08.html",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33509-02.htm", Show),
    ("31795-05.html", Show),
    ("33509-03.html", Accept),
    ("31795-06.html", Do(3, &[ExpSp(500_000, 120), Finish])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ZENATH, Created, "33509-01.htm"),
    (ZENATH, At(1), "33509-04.html"),
    (ZENATH, At(2), "33509-05.html"),
    (ZENATH, At(3), "33509-06.html"),
    (ZENATH, Completed, "33509-07.html"),
    (ADVENTURE_GUILDSMAN, Created, "31795-02.html"),
    (ADVENTURE_GUILDSMAN, At(1), "31795-01.html"),
    (ADVENTURE_GUILDSMAN, At(2), "31795-03.html"),
    (ADVENTURE_GUILDSMAN, At(3), "31795-04.html"),
    (ADVENTURE_GUILDSMAN, Completed, "31795-07.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[("33509-05.html", &[SetCondQuietly(3), Give(SAKUM_SKETCH, 1)])];

pub struct Q10336DividedSakumKanilov;

fn killed() -> String {
    format!("killed_{KANILOV}")
}

impl QuestScript for Q10336DividedSakumKanilov {
    fn id(&self) -> i32 {
        10336
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10336_DividedSakumKanilov"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ZENATH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ZENATH, ADVENTURE_GUILDSMAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KANILOV]
    }
    fn quest_items(&self) -> &[i32] {
        &[SAKUM_SKETCH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_var(&killed(), "1");
            ctx.set_cond(2, true);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
    fn talk_steps(&self) -> &[TalkSteps] {
        TALK_STEPS
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(1) {
            return vec![(KANILOV, false, ctx.get_int(&killed()))];
        }
        Vec::new()
    }
}
