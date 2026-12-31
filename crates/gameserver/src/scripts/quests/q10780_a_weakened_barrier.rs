//! A Weakened Barrier (10780) — port of
//! `dist/game/data/scripts/quests/Q10780_AWeakenedBarrier/`, the Ertheia
//! counterpart of 10398: Andy's eighty Sea of Spores kills, for Bacon.
//!
//! F176: Andy's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Levels, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10398_a_suspicious_badge::SEA_OF_SPORES_MONSTERS;

pub const QUEST_NAME: &str = "Q10780_AWeakenedBarrier";

const ANDY: i32 = 33845;
const BACON: i32 = 33846;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_MONSTERS_NEAR_THE_SEA_OF_SPORES: (i32, bool) = (578011, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33845-01.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33845-02.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33845-04.htm", Show),
    ("33845-05.htm", Show),
    ("33845-06.htm", Accept),
    (
        "33846-03.html",
        ShowAndDo(2, &[StoryReward, ExpSp(15108843, 914), Finish]),
    ),
];

pub struct Q10780AWeakenedBarrier;

impl QuestScript for Q10780AWeakenedBarrier {
    fn id(&self) -> i32 {
        10780
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10780_AWeakenedBarrier"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANDY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDY, BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &SEA_OF_SPORES_MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == ANDY {
            if ctx.is_created() {
                Some("33845-03.htm")
            } else if ctx.is_started() {
                ctx.is_cond(1).then_some("33845-07.html")
            } else {
                return Some(ctx.already_completed_html());
            }
        } else if ctx.is_started() {
            Some(if ctx.is_cond(1) {
                "33846-01.html"
            } else {
                "33846-02.html"
            })
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT_VAR);
        if count < 80 {
            ctx.set_var(KILL_COUNT_VAR, (count + 1).to_string());
            if count + 1 >= 80 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_MONSTERS_NEAR_THE_SEA_OF_SPORES, KILL_COUNT_VAR)
    }
}
