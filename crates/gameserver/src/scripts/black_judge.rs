//! Black Judge AI — port of `dist/game/data/scripts/ai/others/BlackJudge/`.
//! The Dark Judge (30981) lowers a Shilen's Breath of level 3 or more to 2.

use crate::game_loop::combat::death::shilens_breath;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const BLACK_JUDGE: i32 = 30981;

pub struct BlackJudge;

impl QuestScript for BlackJudge {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BlackJudge"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/BlackJudge"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BLACK_JUDGE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BLACK_JUDGE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[BLACK_JUDGE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{BLACK_JUDGE}.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "weakenBreath" {
            return None;
        }
        if shilens_breath::level(ctx.world, ctx.player) >= 3 {
            shilens_breath::set_level(ctx.world, ctx.player, 2);
            Some("30981-01.html".to_string())
        } else {
            Some("30981-02.html".to_string())
        }
    }
}
