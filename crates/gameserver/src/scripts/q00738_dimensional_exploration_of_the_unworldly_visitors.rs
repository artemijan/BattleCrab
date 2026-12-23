//! Dimensional Exploration Of The Unworldly Visitors (738) — port of
//! `dist/game/data/scripts/quests/Q00738_DimensionalExplorationOfTheUnworldlyVisitors/`:
//! Fifty fragments of dimensional energy for Tarti of the Dimensional Crack,
//! daily, between 95 and 106. F176 on the start button. Round 6: the start
//! button refuses a player with the ten reports, as the talk does.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const TARTI: i32 = 34360;
const MONSTERS: [i32; 10] = [
    23755, 23757, 23759, 23760, 23761, 23806, 23807, 23808, 23809, 23810,
];
const DIMENSIONAL_ENERGY_FRAGMENT: i32 = 48163;
const DIMENSIONAL_EXPLORATION_REPORT: i32 = 48164;
const MIN_LEVEL: i32 = 95;
const MAX_LEVEL: i32 = 106;

/// Ten reports end Tarti's investigation. Java asks `== 10`, which only an
/// eleventh report, got through its unchecked start button, gets past.
fn done_for_good(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(DIMENSIONAL_EXPLORATION_REPORT) >= 10
}

pub struct Q00738DimensionalExplorationOfTheUnworldlyVisitors;

impl QuestScript for Q00738DimensionalExplorationOfTheUnworldlyVisitors {
    fn id(&self) -> i32 {
        738
    }

    fn name(&self) -> &'static str {
        "Q00738_DimensionalExplorationOfTheUnworldlyVisitors"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00738_DimensionalExplorationOfTheUnworldlyVisitors"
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
        &[DIMENSIONAL_ENERGY_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level())
            || !ctx.other_quest_completed("Q10571_StrategicReconciliation"))
        .then(|| "34360-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34360-02.htm" | "34360-03.htm" => {}
            "34360-04.htm" => {
                // Round 6: the start button checks the ten reports as the talk
                // does (`34360-08.html`).
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || done_for_good(ctx)
                {
                    return None;
                }
                ctx.start_quest();
            }
            "34360-07.html" if ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL => {
                ctx.give_items(DIMENSIONAL_EXPLORATION_REPORT, 1);
                ctx.add_exp_and_sp(5_379_299_640, 5_379_210);
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100);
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
            (_, _) if ctx.is_created() && done_for_good(ctx) => "34360-08.html",
            (_, _) if ctx.is_created() => "34360-01.htm",
            (_, 1) if ctx.is_started() => "34360-05.html",
            (_, _) if ctx.is_started() => "34360-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(DIMENSIONAL_ENERGY_FRAGMENT, 1, 50, 0.5, true) {
            ctx.set_cond(2, true);
        }
    }
}
