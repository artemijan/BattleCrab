//! 100 Day Subjugation Operation (928) — port of
//! `dist/game/data/scripts/quests/Q00928_100DaySubjugationOperation/`: A
//! hundred souls of the attackers for Lias, off the spirits that the
//! dimension's lost leave behind, daily, from 100, until the hundredth
//! dimensional trace closes it for good. F176 on the start button. F237: the
//! reward button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::{RESTART_VAR, state};

const LIAS: i32 = 34265;
const LILLIM_ROYAL_KNIGHT: i32 = 23801;
const LILLIM_SLAYER: i32 = 23802;
const GIGANTIC_HEALER: i32 = 23803;
const LILLIM_GRAT_MAGUS: i32 = 23804;
const NEPHILM_ROYAL_GUARD: i32 = 23805;
const WANDERING_OF_DIMENSION: i32 = 23806;
const WANDERING_SPIRIT: i32 = 23807;
const LOST_SOUL_DIMENSION: i32 = 23808;
const LOST_DIMENSION_EVIL: i32 = 23809;
const ROAMING_VENGEANCE: i32 = 23810;
const ATTACKERS_SOUL: i32 = 47512;
const LIAS_SUPPLY_ITEMS: i32 = 47504;
const DIMENSIONAL_TRACES: i32 = 47511;
const MIN_LEVEL: i32 = 100;

pub struct Q00928100DaySubjugationOperation;

impl QuestScript for Q00928100DaySubjugationOperation {
    fn id(&self) -> i32 {
        928
    }

    fn name(&self) -> &'static str {
        "Q00928_100DaySubjugationOperation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00928_100DaySubjugationOperation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            LILLIM_ROYAL_KNIGHT,
            LILLIM_SLAYER,
            GIGANTIC_HEALER,
            LILLIM_GRAT_MAGUS,
            NEPHILM_ROYAL_GUARD,
            WANDERING_OF_DIMENSION,
            WANDERING_SPIRIT,
            LOST_SOUL_DIMENSION,
            LOST_DIMENSION_EVIL,
            ROAMING_VENGEANCE,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[ATTACKERS_SOUL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34265-00.html".to_string())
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
            "34265-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = ctx.quest_items_count(DIMENSIONAL_TRACES) >= 99;
                ctx.give_items(DIMENSIONAL_TRACES, 1);
                ctx.give_items(LIAS_SUPPLY_ITEMS, 1);
                ctx.add_exp_and_sp(11_028_245_723, 26_467_790);
                if last {
                    ctx.exit_quest(false, true);
                } else {
                    ctx.exit_quest_type(QuestType::Daily, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                // The hundredth trace closes the quest for good (no restart
                // time): Java's plain "already completed" page.
                return Some(if ctx.get_var(RESTART_VAR).is_some() {
                    ctx.already_completed_daily_html()
                } else {
                    ctx.already_completed_html()
                });
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34265-01.htm",
            (_, 1) if ctx.is_started() => "34265-05.html",
            (_, _) if ctx.is_started() => "34265-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let spirit = match ctx.npc_id {
            LILLIM_ROYAL_KNIGHT => WANDERING_OF_DIMENSION,
            LILLIM_SLAYER => ROAMING_VENGEANCE,
            GIGANTIC_HEALER => LOST_SOUL_DIMENSION,
            LILLIM_GRAT_MAGUS => LOST_DIMENSION_EVIL,
            NEPHILM_ROYAL_GUARD => WANDERING_SPIRIT,
            _ => {
                if ctx.give_item_randomly(ATTACKERS_SOUL, 1, 100, 1.0, true) {
                    ctx.set_cond(2, true);
                }
                return;
            }
        };
        let Some(spot) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(mob) = ctx.add_spawn(spirit, spot, false, 180_000, 0) {
            let player = ctx.player;
            ctx.npc_attack_player_desire(mob, player);
        }
    }
}
