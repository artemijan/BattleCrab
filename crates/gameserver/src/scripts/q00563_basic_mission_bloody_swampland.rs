//! Basic Mission: Bloody Swampland (563) — port of
//! `dist/game/data/scripts/quests/Q00563_BasicMissionBloodySwampland/`:
//! Penny's daily from 86 to 90, for the two quests of Vollodos (583, 584).
//!
//! F176 on the start button. F212: yesterday's 583 and 584 counted for
//! today, and the reward did not need Vollodos at all.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::swampland_dailies;

pub const QUEST_NAME: &str = "Q00563_BasicMissionBloodySwampland";
const PENNY: i32 = 34413;
const VOLLODOS: i32 = 30137;
const SCROLL_OF_ESCAPE_BLOODY_SWAMPLAND: i32 = 39494;
const MIN_LEVEL: i32 = 86;
const MAX_LEVEL: i32 = 90;

pub struct Q00563BasicMissionBloodySwampland;

/// Vollodos has been seen and both his quests are done.
fn is_done(ctx: &QuestCtx) -> bool {
    ctx.is_cond(3)
        || ctx.is_cond(2)
            && ctx.other_quest_done_today(swampland_dailies::Q00583.name)
            && ctx.other_quest_done_today(swampland_dailies::Q00584.name)
}

impl QuestScript for Q00563BasicMissionBloodySwampland {
    fn id(&self) -> i32 {
        563
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00563_BasicMissionBloodySwampland"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY, VOLLODOS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level())).then(|| "nolevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" => {}
            "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34413-06.html" if !is_done(ctx) => {
                // Java's answer to a click before Vollodos's quests are done.
                return ctx.is_started().then(|| "34413-07.html".to_string());
            }
            "34413-06.html" => {
                ctx.give_items(SCROLL_OF_ESCAPE_BLOODY_SWAMPLAND, 1);
                ctx.add_exp_and_sp(429_526_470, 429_510);
                ctx.add_faction_points(Faction::AdventureGuild, 220);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == PENNY {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, _) if is_done(ctx) => "34413-05.html",
            (PENNY, _) => "34413-07.html",
            (_, 1) => {
                ctx.set_cond(2, true);
                "30137-01.html"
            }
            (_, 2) if is_done(ctx) => {
                ctx.set_cond(3, true);
                "30137-02.html"
            }
            (_, 2) => "30137-01.html",
            _ => "30137-02.html",
        };
        Some(page.to_string())
    }
}
