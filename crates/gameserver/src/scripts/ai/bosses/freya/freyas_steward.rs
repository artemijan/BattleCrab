//! Freya's Steward — port of
//! `dist/game/data/scripts/ai/bosses/Freya/FreyasSteward/`: takes a player
//! of 82 to Jinia at the castle gate.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const FREYAS_STEWARD: i32 = 32029;
const TELEPORT_LOC: (i32, i32, i32) = (103_045, -124_361, -2768);
const MIN_LEVEL: i32 = 82;

pub struct FreyasSteward;

impl QuestScript for FreyasSteward {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FreyasSteward"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Freya/FreyasSteward"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FREYAS_STEWARD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FREYAS_STEWARD]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[FREYAS_STEWARD]
    }

    fn on_event(&self, _ctx: &mut QuestCtx, _event: &str) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32029.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("32029-1.html".to_string());
        }
        ctx.teleport_to(TELEPORT_LOC.0, TELEPORT_LOC.1, TELEPORT_LOC.2);
        None
    }
}
