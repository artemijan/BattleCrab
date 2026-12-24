//! Stopping The Wind Dragon (10453) — port of
//! `dist/game/data/scripts/quests/Q10453_StoppingTheWindDragon/`: Lindvior's
//! death for Jenna, for the one who strikes last, once, from 95. F176 on the
//! start button. F237: the pay was there for the button alone.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const JENNA: i32 = 33872;
const LINDVIOR: i32 = 29240;
const LINDVIOR_SLAYERS_HELMET: i32 = 37497;
const MIN_LEVEL: i32 = 95;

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "adens_wizard_jenna_q10453_0.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "adens_wizard_jenna_q10453_2.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "adens_wizard_jenna_q10453_5.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(2_147_483_500, 37_047_780);
                ctx.give_items(LINDVIOR_SLAYERS_HELMET, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("adens_wizard_jenna_q10453_6.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "adens_wizard_jenna_q10453_1.htm",
            (_, 1) if ctx.is_started() => "adens_wizard_jenna_q10453_3.html",
            (_, 2) if ctx.is_started() => "adens_wizard_jenna_q10453_4.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
