//! The Road To Destruction (10701) — port of
//! `dist/game/data/scripts/quests/Q10701_TheRoadToDestruction/`: Keucereus'
//! introduction carried to Allenos at the Seed of Destruction, once, from 93.
//! F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEUCEREUS: i32 = 32548;
const ALLENOS: i32 = 32526;
const KEUCEREUS_INTRODUCTION_SOD: i32 = 38577;
const MIN_LEVEL: i32 = 93;

pub struct Q10701TheRoadToDestruction;

impl QuestScript for Q10701TheRoadToDestruction {
    fn id(&self) -> i32 {
        10701
    }

    fn name(&self) -> &'static str {
        "Q10701_TheRoadToDestruction"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10701_TheRoadToDestruction"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS, ALLENOS]
    }

    fn quest_items(&self) -> &[i32] {
        &[KEUCEREUS_INTRODUCTION_SOD]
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
                ctx.give_items(KEUCEREUS_INTRODUCTION_SOD, 1);
            }
            "32526-02.html" if ctx.is_cond(1) => {
                ctx.give_adena(17_612, true);
                ctx.add_exp_and_sp(8_173_305, 1_961);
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
            (ALLENOS, _) if ctx.is_started() => "32526-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
