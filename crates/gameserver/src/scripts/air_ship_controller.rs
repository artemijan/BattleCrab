//! The clan airship docks' controllers (`vehicles/AirShipController` and its
//! four subclasses): their page, and summon / board / register. The rest is
//! `game_loop::space::clan_airships`.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::clan_airships::{self, DOCKS};

/// One dock's controller script, by index into [`DOCKS`].
pub struct AirShipController(pub usize);

impl QuestScript for AirShipController {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        DOCKS[self.0].name
    }
    fn html_dir(&self) -> &'static str {
        match self.0 {
            0 => "vehicles/SoIController",
            1 => "vehicles/SoDController",
            2 => "vehicles/KeucereusNorthController",
            _ => "vehicles/KeucereusSouthController",
        }
    }
    fn start_npcs(&self) -> &[i32] {
        std::slice::from_ref(&DOCKS[self.0].npc_id)
    }
    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&DOCKS[self.0].npc_id)
    }
    fn first_talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&DOCKS[self.0].npc_id)
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (player, npc) = (ctx.player, ctx.npc);
        clan_airships::on_controller_event(ctx.world, self.0, player, npc, event)
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
}
