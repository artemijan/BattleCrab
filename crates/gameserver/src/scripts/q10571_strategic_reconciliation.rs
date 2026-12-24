//! Strategic Reconciliation (10571) — port of
//! `dist/game/data/scripts/quests/Q10571_StrategicReconciliation/`: fifty
//! Dimensional Traces for Tarti. F176 on the start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const TARTI: i32 = 34360;
const DIMENSIONAL_TRACES: i32 = 48162;
const MONSTERS: [i32; 10] = [
    // Dimensional Crack
    23755, // Wandering Dead of the Dimension
    23757, // Lost Soul of the Dimension
    23759, // Roaming Vengeance of the Dimension
    23760, // Dimensional Vagabond
    23761, // Dimension Dissolver
    // Dimensional Rift
    23806, // Wandering Dead of the Dimension
    23807, // Wandering Dimensional Spirit
    23808, // Lost Soul of the Dimension
    23809, // Lost Dimensional Evil Thoughts
    23810, // Roaming Vengeance of the Dimension
];
const MIN_LEVEL: i32 = 95;
const MAX_LEVEL: i32 = 106;

pub struct Q10571StrategicReconciliation;

impl QuestScript for Q10571StrategicReconciliation {
    fn id(&self) -> i32 {
        10571
    }
    fn name(&self) -> &'static str {
        "Q10571_StrategicReconciliation"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10571_StrategicReconciliation"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TARTI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TARTI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[DIMENSIONAL_TRACES]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "34360-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34360-02.htm" | "34360-03.htm" => {}
            "34360-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34360-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(10_758_599_280, 10_758_420);
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100);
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
        let page = match ctx.cond() {
            _ if ctx.is_created() => "34360-01.htm",
            1 => "34360-05.html",
            _ => "34360-06.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(1) && ctx.give_item_randomly(DIMENSIONAL_TRACES, 1, 50, 0.5, true) {
            ctx.set_cond(2, true);
        }
    }
}
