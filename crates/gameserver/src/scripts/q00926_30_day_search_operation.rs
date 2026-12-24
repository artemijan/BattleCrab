//! 30 Day Search Operation (926) — port of
//! `dist/game/data/scripts/quests/Q00926_30DaySearchOperation/`: A hundred
//! spirit fragments of the dimensional wanderers for Beloa, daily, between 95
//! and 102. F176 on the start button. F237: the reward button paid at any
//! step.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const BELOA: i32 = 34227;
const WANDERING_OF_DIMENSION: i32 = 23755;
const LOST_SOUL_DIMENSION: i32 = 23757;
const ROAMING_VENGEANCE: i32 = 23759;
const SPIRIT_FRAGMENTS: i32 = 46785;
const BELOAS_SUPPLY_ITEMS: i32 = 47043;
const REMNANT_OF_THE_RIFT: i32 = 46787;
const MIN_LEVEL: i32 = 95;
const MAX_LEVEL: i32 = 102;

pub struct Q0092630DaySearchOperation;

impl QuestScript for Q0092630DaySearchOperation {
    fn id(&self) -> i32 {
        926
    }

    fn name(&self) -> &'static str {
        "Q00926_30DaySearchOperation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00926_30DaySearchOperation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            WANDERING_OF_DIMENSION,
            LOST_SOUL_DIMENSION,
            ROAMING_VENGEANCE,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[SPIRIT_FRAGMENTS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34227-00.html".to_string())
        } else if ctx.player_level() > MAX_LEVEL {
            Some(ctx.no_quest_html())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34227-02.htm" | "34227-03.htm" => {}
            "34227-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34227-07.html" if ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL => {
                ctx.give_items(REMNANT_OF_THE_RIFT, 1);
                ctx.give_items(BELOAS_SUPPLY_ITEMS, 1);
                ctx.add_exp_and_sp(1_507_592_779, 3_618_222);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34227-01.htm",
            (_, 1) if ctx.is_started() => "34227-05.html",
            (_, _) if ctx.is_started() => "34227-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(SPIRIT_FRAGMENTS, 1, 100, 1.0, true) {
            ctx.set_cond(2, true);
        }
    }
}
