//! Makkum In The Dimension (10658) — port of
//! `dist/game/data/scripts/quests/Q10658_MakkumInTheDimension/`: Makkum's
//! death in the Dimensional Rift for Lias, for one of six pieces of a set,
//! once, from 100 after "100 Day Subjugation Operation" with a hundred traces
//! of the dimension. F176 on the start button. F237: the reward was named by
//! the client and could be any item. The instance (`dimension_makkum`) moves
//! the quest on.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIAS: i32 = 34265;
const DIMENSIONAL_TRACES: i32 = 47511;
const MIN_LEVEL: i32 = 100;

/// The six prizes on Lias' page.
const PRIZES: std::ops::RangeInclusive<i32> = 47505..=47510;
pub struct Q10658MakkumInTheDimension;

impl QuestScript for Q10658MakkumInTheDimension {
    fn id(&self) -> i32 {
        10658
    }

    fn name(&self) -> &'static str {
        "Q10658_MakkumInTheDimension"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10658_MakkumInTheDimension"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q00928_100DaySubjugationOperation")
            || ctx.quest_items_count(DIMENSIONAL_TRACES) < 100)
            .then(|| "34265-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34265-02.htm" | "34265-03.htm" => {}
            "34265-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            other if ctx.is_cond(2) => {
                let prize: i32 = other.strip_prefix("giveReward_")?.parse().ok()?;
                if !PRIZES.contains(&prize) {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(4_303_647_428, 10_328_753);
                ctx.take_items(DIMENSIONAL_TRACES, -1);
                ctx.exit_quest(false, true);
                return Some("34265-07.html".to_string());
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
            (_, _) if ctx.is_created() => "34265-01.htm",
            (_, 1) if ctx.is_started() => "34265-05.html",
            (_, _) if ctx.is_started() => "34265-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
