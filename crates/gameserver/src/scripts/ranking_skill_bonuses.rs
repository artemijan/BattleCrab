//! `ai/others/RankingSkillBonuses`: the ranking's skills at login
//! ([`crate::game_loop::upkeep::ranking::apply_skill_bonuses`]).

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct RankingSkillBonuses;

impl QuestScript for RankingSkillBonuses {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RankingSkillBonuses"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        crate::game_loop::upkeep::ranking::apply_skill_bonuses(
            ctx.world,
            ctx.client_id,
            ctx.player,
        );
    }
}
