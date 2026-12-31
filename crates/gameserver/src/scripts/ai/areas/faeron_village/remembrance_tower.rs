//! Remembrance Tower (33989) — port of
//! `dist/game/data/scripts/ai/areas/FaeronVillage/RemembranceTower/`: its
//! page, and the `action` event (its page's button, or Q10740's relics) that
//! lights the tower's emitter for 3 s.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const SCRIPT_NAME: &str = "RemembranceTower";

const REMEMBRANCE_TOWER: i32 = 33989;
const EMITTER_ID: i32 = 17_250_700;

pub struct RemembranceTower;

impl QuestScript for RemembranceTower {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT_NAME
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FaeronVillage/RemembranceTower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[REMEMBRANCE_TOWER]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        if event == "action" && npc != 0 && ctx.npc_script_value_of(npc) == 0 {
            ctx.npc_broadcast_event_trigger(npc, EMITTER_ID, true);
            ctx.set_npc_script_value_of(npc, 1);
            ctx.add_timer("TRIGGER", 3000, npc, 0);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event == "TRIGGER" && npc != 0 {
            ctx.set_npc_script_value_of(npc, 0);
            ctx.npc_broadcast_event_trigger(npc, EMITTER_ID, false);
        }
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
