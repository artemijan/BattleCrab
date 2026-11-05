//! `ai/others/CastleSideEffect`: a player entering one of the nine castle
//! town script zones gets an `ExCastleState` (castle id, side) for every
//! castle, in `CastleManager.getCastles()` order.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `ZONE_ID`: the `custom_script.xml` "… Castle Town Event" zones.
const ZONE_ID: &[i32] = &[
    11020, // Giran
    11027, // Gludio
    11028, // Dion
    11029, // Oren
    11031, // Aden
    11032, // Goddard
    11033, // Rune
    11034, // Heine
    11035, // Shuttgard
];

pub struct CastleSideEffect;

impl QuestScript for CastleSideEffect {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleSideEffect"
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
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn enter_zone_ids(&self) -> &[i32] {
        ZONE_ID
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if !ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&creature)
        {
            return;
        }
        let packets: Vec<Vec<u8>> = ctx
            .world
            .castles
            .iter()
            .map(|c| crate::network::server_packets::ex_castle_state(c.id, c.side))
            .collect();
        for pkt in packets {
            crate::game_loop::helpers::send_to_player(ctx.world, creature, pkt);
        }
    }
}
