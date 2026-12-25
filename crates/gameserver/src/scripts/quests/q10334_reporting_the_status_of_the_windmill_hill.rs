//! Reporting the Status of the Windmill Hill (10334) — port of
//! `dist/game/data/scripts/quests/Q10334_ReportingTheStatusOfTheWindmillHill/`:
//! Schunain sends the report back to Bathis.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10334_ReportingTheStatusOfTheWindmillHill";

// NPCs
const SCHUNAIN: i32 = 33508;
const BATHIS: i32 = 30332;

const MIN_LEVEL: i32 = 22;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

pub struct Q10334ReportingTheStatusOfTheWindmillHill;

impl QuestScript for Q10334ReportingTheStatusOfTheWindmillHill {
    fn id(&self) -> i32 {
        10334
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10334_ReportingTheStatusOfTheWindmillHill"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SCHUNAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SCHUNAIN, BATHIS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33508-07.html".to_string());
        }
        if !ctx.other_quest_completed(crate::scripts::quests::q10333_disappeared_sakum::QUEST_NAME)
        {
            return Some("33508-06.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33508-06.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33508-02.htm" | "30332-02.html" => Some(event.to_string()),
            "33508-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                Some(event.to_string())
            }
            "30332-03.html" if ctx.is_cond(1) => {
                ctx.add_exp_and_sp(200000, 48);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let schunain = ctx.npc_id == SCHUNAIN;
        let html = if ctx.is_created() {
            if schunain {
                "33508-01.htm".to_string()
            } else {
                ctx.no_quest_html()
            }
        } else if ctx.is_started() {
            if schunain {
                "33508-04.html"
            } else {
                "30332-01.html"
            }
            .to_string()
        } else if schunain {
            "33508-05.html".to_string()
        } else {
            "30332-04.html".to_string()
        };
        Some(html)
    }
}
