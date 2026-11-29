//! The Capture the Flag event's player-facing hooks — the manager (NPC
//! 70012) and the two flags (82016, 82017). The lifecycle runs on the team
//! engine in [`tvt`] under [`ctf::CTF`]; this is the thin `QuestScript` that
//! routes `onFirstTalk`/`onEvent` (Java `custom/events/CaptureTheFlag/CtF`).

use crate::game_loop::events::{ctf, tvt};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Ctf;

impl QuestScript for Ctf {
    fn id(&self) -> i32 {
        // Not a real quest — an event script (Java `Event`); no quest id.
        -1
    }

    fn name(&self) -> &'static str {
        ctf::NAME
    }

    fn html_dir(&self) -> &'static str {
        "custom/events/CaptureTheFlag"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ctf::MANAGER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ctf::MANAGER, ctf::BLUE_FLAG_NPC, ctf::RED_FLAG_NPC]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[ctf::MANAGER, ctf::BLUE_FLAG_NPC, ctf::RED_FLAG_NPC]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        // The whole window is `on_first_talk`; a bare talk shows nothing.
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        tvt::on_first_talk(ctx.world, &ctf::CTF, ctx.player, ctx.npc)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        tvt::on_manager_event(ctx.world, &ctf::CTF, ctx.client_id, ctx.player, event)
    }

    fn is_event(&self) -> bool {
        true
    }

    fn event_start(&self, ctx: &mut QuestCtx) -> bool {
        tvt::event_start(ctx.world, &ctf::CTF)
    }

    fn event_stop(&self, ctx: &mut QuestCtx) -> bool {
        tvt::event_stop(ctx.world, &ctf::CTF)
    }
}
