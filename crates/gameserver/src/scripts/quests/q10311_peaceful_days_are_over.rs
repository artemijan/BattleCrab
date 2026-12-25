//! Peaceful Days Are Over (10311) — port of
//! `dist/game/data/scripts/quests/Q10311_PeacefulDaysAreOver/`: Selina sends
//! the player to ask Slaski about Magmeld. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10312_abandoned_gods_creature::QUEST_NAME as GODS_CREATURE;

pub const QUEST_NAME: &str = "Q10311_PeacefulDaysAreOver";

const SELINA: i32 = 33032;
const SLASKI: i32 = 32893;
const MIN_LEVEL: i32 = 90;

pub struct Q10311PeacefulDaysAreOver;

impl QuestScript for Q10311PeacefulDaysAreOver {
    fn id(&self) -> i32 {
        10311
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10311_PeacefulDaysAreOver"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SELINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SELINA, SLASKI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(GODS_CREATURE))
            .then(|| "33032-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33032-02.htm" | "33032-03.htm" | "32893-02.html" | "32893-03.html"
            | "32893-04.html" => {}
            "33032-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32893-05.html" if ctx.is_cond(1) => {
                ctx.give_adena(489_220, false);
                ctx.add_exp_and_sp(7_168_395, 1_720);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            SELINA if ctx.is_created() => "33032-01.htm",
            SELINA if ctx.is_completed() => "Complete.html",
            SELINA => "33032-05.html",
            _ if ctx.is_completed() => "32893-00.html",
            _ if ctx.is_cond(1) => "32893-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
