//! `custom/events/Elpies` — the hooks; the event is
//! [`crate::game_loop::events::elpies`].

use crate::game_loop::events::elpies;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Elpies;

impl QuestScript for Elpies {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        elpies::NAME
    }
    fn html_dir(&self) -> &'static str {
        "custom/events/Elpies"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[elpies::ELPY]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        elpies::on_kill(ctx.world, ctx.npc, ctx.player);
    }
    fn is_event(&self) -> bool {
        true
    }
    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        elpies::event_start(ctx.world, ctx.player)
    }
    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        elpies::event_stop(ctx.world)
    }
}
