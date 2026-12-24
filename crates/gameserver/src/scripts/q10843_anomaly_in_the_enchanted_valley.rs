//! Anomaly In The Enchanted Valley (10843) — port of
//! `dist/game/data/scripts/quests/Q10843_AnomalyInTheEnchantedValley/`:
//! Cronos' worry about the Enchanted Valley, carried to Mimyu, once, from 100.
//! F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CRONOS: i32 = 30610;
const MIMYU: i32 = 30747;
const SOE: i32 = 46257;
const MIN_LEVEL: i32 = 100;
const TALK_TO_MIMYU: i32 = 584305;

pub struct Q10843AnomalyInTheEnchantedValley;

impl QuestScript for Q10843AnomalyInTheEnchantedValley {
    fn id(&self) -> i32 {
        10843
    }

    fn name(&self) -> &'static str {
        "Q10843_AnomalyInTheEnchantedValley"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10843_AnomalyInTheEnchantedValley"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CRONOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CRONOS, MIMYU]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30610-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30610-02.htm" | "30610-03.htm" | "30610-04.htm" | "30747-02.html" => {}
            "30610-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(SOE, 1);
                }
                ctx.send_screen_message_npc_string(TALK_TO_MIMYU, 2, 8000);
            }
            "30747-03.html" if ctx.is_cond(1) => {
                ctx.give_items(SOE, 3);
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
            (CRONOS, _) if ctx.is_created() => "30610-01.htm",
            (CRONOS, 1) if ctx.is_started() => "30610-06.html",
            (MIMYU, 1) if ctx.is_started() => "30747-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
