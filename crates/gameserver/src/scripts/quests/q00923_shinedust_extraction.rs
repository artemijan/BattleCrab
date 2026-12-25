//! Shinedust Extraction (923) — port of
//! `dist/game/data/scripts/quests/Q00923_ShinedustExtraction/`: Shining dust
//! for Shumadriba: 200 to 600 of it, more for those the Giant Trackers trust,
//! daily, from 100. F176 on the start button. F237: the larger missions could
//! be taken by a forged button, or changed for another once under way.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{SHUMADRIBA, ShumadribaDaily};

const MONSTERS: [i32; 12] = [
    23748, 23733, 23734, 23746, 23747, 23739, 23740, 23741, 23742, 23743, 23744, 23745,
];
const SHINING_DUST: i32 = 46747;

const DAILY: ShumadribaDaily = ShumadribaDaily {
    basic_box: 47184,
    intermediate_box: 47185,
    advanced_box: 47186,
};
pub struct Q00923ShinedustExtraction;

impl QuestScript for Q00923ShinedustExtraction {
    fn id(&self) -> i32 {
        923
    }

    fn name(&self) -> &'static str {
        "Q00923_ShinedustExtraction"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00923_ShinedustExtraction"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[SHINING_DUST]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        DAILY.start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        DAILY.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        DAILY.on_talk(self, ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            let cond = ctx.cond();
            if (2..=4).contains(&cond)
                && ctx.give_item_randomly(SHINING_DUST, 1, i64::from(cond - 1) * 200, 1.0, true)
            {
                ctx.set_cond(cond + 3, true);
            }
        }
    }
}
