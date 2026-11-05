//! `custom/events/Rabbits` — the hooks; the event is
//! [`crate::game_loop::events::rabbits`].

use crate::game_loop::events::rabbits::{self, CHEST, NPC_MANAGER};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Rabbits;

impl QuestScript for Rabbits {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        rabbits::NAME
    }
    fn html_dir(&self) -> &'static str {
        "custom/events/Rabbits"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NPC_MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NPC_MANAGER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[NPC_MANAGER, CHEST]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[CHEST]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[CHEST]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "900101-1.htm" => Some(event.to_string()),
            "transform" => {
                rabbits::transform(ctx.world, ctx.player);
                None
            }
            _ => None,
        }
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        rabbits::on_skill_see(ctx.world, ctx.npc, ctx.player, skill_id);
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let skill = ctx.attack_skill_id();
        rabbits::on_attack(ctx.world, ctx.npc, ctx.player, skill);
    }
    fn is_event(&self) -> bool {
        true
    }
    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        rabbits::event_start(ctx.world, ctx.player)
    }
    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        rabbits::event_stop(ctx.world)
    }
}
