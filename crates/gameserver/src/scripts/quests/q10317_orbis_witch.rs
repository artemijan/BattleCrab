//! Orbis' Witch (10317) — port of
//! `dist/game/data/scripts/quests/Q10317_OrbisWitch/`: Opera sends the player
//! to Lydia in the Orbis Temple. F217.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10316_undecaying_memory_of_the_past::QUEST_NAME as MEMORY_OF_THE_PAST;

pub const QUEST_NAME: &str = "Q10317_OrbisWitch";

const OPERA: i32 = 32946;
const LYDIA: i32 = 32892;
const MIN_LEVEL: i32 = 95;

pub struct Q10317OrbisWitch;

impl QuestScript for Q10317OrbisWitch {
    fn id(&self) -> i32 {
        10317
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10317_OrbisWitch"
    }
    fn start_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OPERA, LYDIA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(MEMORY_OF_THE_PAST))
            .then(|| "32946-09.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32946-02.html" | "32946-03.html" | "32946-04.html" | "32946-05.htm" => {}
            "32946-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32892-02.html" if ctx.is_cond(1) => {
                ctx.give_adena(506_760, false);
                ctx.add_exp_and_sp(7_412_805, 1_779);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            OPERA if ctx.is_created() => "32946-01.htm",
            OPERA if ctx.is_completed() => "32946-08.html",
            OPERA => "32946-07.html",
            _ if ctx.is_cond(1) => "32892-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
