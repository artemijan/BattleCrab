//! Before The Guide (10559) — port of
//! `dist/game/data/scripts/quests/Q10559_BeforeTheGuide/`: the Monk of Chaos
//! sends a new knight on to Herphah in Aden, once. F176 on the start button.
//! F237: it asks for "Hidden in Chaos" (10558), which is an empty shell in
//! Java, so nobody could begin; the awakening before it (10556 or 10557) is
//! asked for instead. Herphah's last page was never shown.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MONK_OF_CHAOS: i32 = 33880;
const HERPHAH: i32 = 34362;
const BALTHUS_KNIGHT_BRACLET: i32 = 48277;

pub struct Q10559BeforeTheGuide;

impl QuestScript for Q10559BeforeTheGuide {
    fn id(&self) -> i32 {
        10559
    }

    fn name(&self) -> &'static str {
        "Q10559_BeforeTheGuide"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10559_BeforeTheGuide"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS, HERPHAH]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[MONK_OF_CHAOS, HERPHAH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q10556_ForgottenPowerStartOfFate")
            && !ctx.other_quest_completed("Q10557_NewPowerWindsOfFate"))
        .then(|| "monk_chaos_q10559_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some("monk_chaos_q10559_04.htm".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (MONK_OF_CHAOS, _) if ctx.is_created() => "monk_chaos_q10559_01.htm",
            (_, _) if ctx.is_created() => "herphah_q10559_01.htm",
            (MONK_OF_CHAOS, _) if ctx.is_started() => "monk_chaos_q10559_05.htm",
            (_, _) if ctx.is_started() => "herphah_q10559_02.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        match (ctx.npc_id, reply) {
            (MONK_OF_CHAOS, 1) => ctx.show_html_file("monk_chaos_q10559_03.htm"),
            (MONK_OF_CHAOS, 2) if ctx.is_started() => ctx.teleport_to(146516, 26833, -2200),
            (HERPHAH, 10) if ctx.is_started() => {
                ctx.exit_quest(false, true);
                ctx.tutorial_show_id(25);
                ctx.give_items(BALTHUS_KNIGHT_BRACLET, 1);
                ctx.show_html_file("herphah_q10559_03.htm");
            }
            _ => {}
        }
    }
}
