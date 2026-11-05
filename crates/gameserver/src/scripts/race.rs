//! `custom/events/Race` — the hooks and pages; the event is
//! [`crate::game_loop::events::race`].

use crate::game_loop::events::race::{self, START_NPC, STOP_NPC};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Race;

impl QuestScript for Race {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        race::NAME
    }
    fn html_dir(&self) -> &'static str {
        "custom/events/Race"
    }
    fn start_npcs(&self) -> &[i32] {
        &[START_NPC, STOP_NPC]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[START_NPC, STOP_NPC]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[START_NPC, STOP_NPC]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(race::on_first_talk(ctx.world, ctx.player, ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        race::on_event(ctx.world, ctx.player, event)
    }
    fn is_event(&self) -> bool {
        true
    }
    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        race::event_start(ctx.world, ctx.player)
    }
    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        race::event_stop(ctx.world)
    }
    /// `Race.eventBypass`, then `showMenu` (`admin_menu.htm`, no NPC).
    fn event_bypass(&self, ctx: &mut QuestCtx, bypass: &str) -> bool {
        if !race::event_bypass(ctx.world, ctx.player, bypass) {
            return false;
        }
        ctx.send_plain_html("admin_menu.htm");
        true
    }
}
