//! Waiting for Pa'agrio (789) — port of
//! `dist/game/data/scripts/quests/Q00789_WaitingForPaagrio/`: Magma ores of
//! the dwarven Hellfire for Harp Zu Hestui, 100 to 400 of them, paid by the
//! hundred, daily, between 97 and 99. F176 on the start button. F237: the step
//! that pays was never set before the four hundredth ore, the pay for the four
//! hundred was under another NPC's button, and the next day it could not be
//! taken.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const HARP_ZU_HESTUI: i32 = 34014;
const MONSTERS: [i32; 18] = [
    23487, 23488, 23489, 23490, 23491, 23492, 23493, 23494, 23495, 23496, 23497, 23498, 23499,
    23500, 23501, 23502, 23503, 23504,
];
const MAGMA_ORE: i32 = 45449;
const HARPS_REWARD_BOX: i32 = 45451;
const MIN_LEVEL: i32 = 97;
const MAX_LEVEL: i32 = 99;

pub struct Q00789WaitingForPaagrio;

impl QuestScript for Q00789WaitingForPaagrio {
    fn id(&self) -> i32 {
        789
    }

    fn name(&self) -> &'static str {
        "Q00789_WaitingForPaagrio"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00789_WaitingForPaagrio"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HARP_ZU_HESTUI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HARP_ZU_HESTUI]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[MAGMA_ORE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.player_level() > MAX_LEVEL)
            .then(|| "harpe_zu_hestui_q0789_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "harpe_zu_hestui_q0789_03.htm"
            | "harpe_zu_hestui_q0789_04.htm"
            | "harpe_zu_hestui_q0789_05.htm"
            | "harpe_zu_hestui_q0789_13.htm" => {}
            "quest_accept" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some("harpe_zu_hestui_q0789_06.htm".to_string());
            }
            "continue" => {
                return Some("harpe_zu_hestui_q0789_06.htm".to_string());
            }
            "harpe_zu_hestui_q0789_12.htm"
            | "harpe_zu_hestui_q0789_14.htm"
            | "harpe_zu_hestui_q0789_15.htm"
            | "harpe_zu_hestui_q0789_16.htm"
                if ctx.cond() >= 2 =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let share = (ctx.quest_items_count(MAGMA_ORE) / 100).clamp(1, 4);
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.add_exp_and_sp(3_015_185_490 * share, 7_236_360 * share);
                ctx.give_items(HARPS_REWARD_BOX, share.min(3));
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
            (_, _) if ctx.is_created() => "harpe_zu_hestui_q0789_01.htm",
            (_, 1) if ctx.is_started() => "harpe_zu_hestui_q0789_07.htm",
            (_, 3) if ctx.is_started() => "harpe_zu_hestui_q0789_11.htm",
            (_, _) if ctx.is_started() => match ctx.quest_items_count(MAGMA_ORE) {
                ..200 => "harpe_zu_hestui_q0789_08.htm",
                200..300 => "harpe_zu_hestui_q0789_09.htm",
                _ => "harpe_zu_hestui_q0789_10.htm",
            },
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) && !ctx.is_cond(2) {
            return;
        }
        if ctx.give_item_randomly(MAGMA_ORE, 1, 400, 1.0, true) {
            ctx.set_cond(3, true);
        } else if ctx.is_cond(1) && ctx.quest_items_count(MAGMA_ORE) >= 100 {
            ctx.set_cond(2, true);
        }
    }
}
