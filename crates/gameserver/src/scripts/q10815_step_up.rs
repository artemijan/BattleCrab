//! Step Up (10815) — port of `dist/game/data/scripts/quests/Q10815_StepUp/`: a
//! hundred and twenty lines on the world chat for Sir Eric Rodemai's rune and
//! certificate, once, from 99 while Lionel's first test is on. F176 on the
//! start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const SIR_ERIC_RODEMAI: i32 = 30868;
const RODEMAI_RUNE: i32 = 45642;
const SIR_ERIC_RODEMAI_CERTIFICATE: i32 = 45626;
const MIN_LEVEL: i32 = 99;
const WORLD_CHAT_COUNT: i32 = 120;
const WORLD_CHAT: i32 = 581511;

const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";
pub struct Q10815StepUp;

impl QuestScript for Q10815StepUp {
    fn id(&self) -> i32 {
        10815
    }

    fn name(&self) -> &'static str {
        "Q10815_StepUp"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10815_StepUp"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30868-09.htm".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30868-05.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30868-02.htm" | "30868-03.htm" => {}
            "30868-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30868-08.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(RODEMAI_RUNE, 1);
                ctx.give_items(SIR_ERIC_RODEMAI_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
                ctx.forward_script_event(MAIN, "SUBQUEST_FINISHED_NOTIFY");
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
            (_, _) if ctx.is_created() => "30868-01.htm",
            (_, 1) if ctx.is_started() => "30868-06.html",
            (_, 2) if ctx.is_started() => "30868-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(WORLD_CHAT, true, ctx.get_int("chat"))]
    }

    fn on_world_chat(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let lines = ctx.get_int("chat") + 1;
        ctx.set_var("chat", lines.to_string());
        if lines >= WORLD_CHAT_COUNT {
            ctx.set_cond(2, true);
        }
        ctx.send_npc_log_list();
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
