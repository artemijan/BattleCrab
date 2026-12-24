//! In Search Of The Cause (10829) — port of
//! `dist/game/data/scripts/quests/Q10829_InSearchOfTheCause/`: Seresin's
//! question about the Garden of Spirits, carried past Belas and Ferin to
//! Cyphona, once, from 100. F176 on the start button. F237: the last button
//! paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const SERESIN: i32 = 30657;
const BELAS: i32 = 34056;
const FERIN: i32 = 34054;
const CYPHONIA: i32 = 34055;
const MIN_LEVEL: i32 = 100;
const SOE: i32 = 46158;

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30657-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30657-02.htm" | "30657-03.htm" | "34054-02.html" => {}
            "30657-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34054-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(4, true);
            }
            "34055-03.html" if ctx.is_cond(4) => {
                ctx.give_items(SOE, 1);
                ctx.add_exp_and_sp(55_369_440, 132_885);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (SERESIN, _) if ctx.is_created() => "30657-01.htm",
            (SERESIN, 1) if ctx.is_started() => "30657-05.html",
            (BELAS, 2) if ctx.is_started() => "34056-01.html",
            (BELAS, 4) if ctx.is_started() => "34056-02.html",
            (FERIN, 2) if ctx.is_started() => "34054-01.html",
            (FERIN, 4) if ctx.is_started() => "34054-04.html",
            (CYPHONIA, 2) if ctx.is_started() => "34055-01.html",
            (CYPHONIA, 4) if ctx.is_started() => "34055-02.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
