//! The Flight Devices of `vehicles/AirShipGludioGracia` (32607 Keucereus,
//! 32609 Gludio): their page, and its "Board the airship" button. The ship
//! itself is `game_loop::space::airships`.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::airships;

pub struct AirShipGludioGracia;

impl QuestScript for AirShipGludioGracia {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AirShipGludioGracia"
    }
    fn html_dir(&self) -> &'static str {
        "vehicles/AirShipGludioGracia"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &airships::CONTROLLERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `onEvent`: whatever the event, board.
    fn on_event(&self, ctx: &mut QuestCtx, _event: &str) -> Option<String> {
        airships::board_from_device(ctx.world, ctx.player);
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
}
