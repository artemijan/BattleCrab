//! `ai/others/OrcFortress`: the fortress battle's scripts. `GregSentry`
//! drops the Combat Flag ([`crate::game_loop::siege::combat_flag`]).

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::siege::combat_flag;

pub struct GregSentry;

impl QuestScript for GregSentry {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GregSentry"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OrcFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[combat_flag::GREG_SENTRY]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        combat_flag::on_greg_sentry_killed(ctx.world, ctx.npc, ctx.player);
    }
}
