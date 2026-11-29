//! The Deathmatch event manager's player-facing hooks (NPC 70011): Java
//! `custom/events/Deathmatch`'s `onFirstTalk`/`onEvent` and the event
//! lifecycle. The runtime lives in [`deathmatch`].

use crate::game_loop::events::deathmatch;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Deathmatch;

impl QuestScript for Deathmatch {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        deathmatch::NAME
    }

    fn html_dir(&self) -> &'static str {
        "custom/events/Deathmatch"
    }

    fn start_npcs(&self) -> &[i32] {
        // Java registers no start NPC (`addTalkId` + `addFirstTalkId` only).
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[deathmatch::MANAGER]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[deathmatch::MANAGER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        deathmatch::on_first_talk(ctx.world, ctx.player, ctx.npc)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        deathmatch::on_event(ctx.world, ctx.client_id, ctx.player, event)
    }

    fn is_event(&self) -> bool {
        true
    }

    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        deathmatch::event_start(ctx.world)
    }

    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        deathmatch::event_stop(ctx.world)
    }
}
