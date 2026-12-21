//! The Road To Infinity (10702) — port of
//! `dist/game/data/scripts/quests/Q10702_TheRoadToInfinity/`: Keucereus'
//! introduction carried to Tepios at the Seed of Infinity, once, from 95. F176
//! on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEUCEREUS: i32 = 32548;
const TEPIOS: i32 = 32603;
const KEUCEREUS_INTRODUCTION_SOI: i32 = 38578;
const MIN_LEVEL: i32 = 95;

pub struct Q10702TheRoadToInfinity;

impl QuestScript for Q10702TheRoadToInfinity {
    fn id(&self) -> i32 {
        10702
    }

    fn name(&self) -> &'static str {
        "Q10702_TheRoadToInfinity"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10702_TheRoadToInfinity"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS, TEPIOS]
    }

    fn quest_items(&self) -> &[i32] {
        &[KEUCEREUS_INTRODUCTION_SOI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32548-06.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32548-02.htm" | "32548-03.htm" => {}
            "32548-04.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.give_items(KEUCEREUS_INTRODUCTION_SOI, 1);
            }
            "32603-02.html" if ctx.is_cond(1) => {
                ctx.give_adena(18_243, true);
                ctx.add_exp_and_sp(8_528_625, 2_046);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == KEUCEREUS {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (KEUCEREUS, _) if ctx.is_created() => "32548-01.htm",
            (KEUCEREUS, _) if ctx.is_started() => "32548-05.html",
            (TEPIOS, _) if ctx.is_started() => "32603-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
