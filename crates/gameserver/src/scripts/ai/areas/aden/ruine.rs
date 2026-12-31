//! Ruine — port of `ai/areas/Aden/Ruine`: the way from Aden to the Dimensional
//! Crack and the Dimensional Rift.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const RUINE: i32 = 34229;
const MIN_LEVEL_CRACK: i32 = 95;
const MIN_LEVEL_RIFT: i32 = 100;
const DIMENSIONAL_CRACK: (i32, i32, i32) = (-119_304, -182_456, -6752);
const DIMENSIONAL_RIFT: (i32, i32, i32) = (140_629, 79672, -5424);

pub struct Ruine;

impl QuestScript for Ruine {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Ruine"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Aden/Ruine"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUINE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUINE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RUINE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("cod_aden_officer001.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (min_level, (x, y, z)) = match event {
            "cod_aden_officer001.htm" | "cod_aden_officer004.htm" | "cod_aden_officer005.htm" => {
                return Some(event.to_string());
            }
            "crack_teleport" => (MIN_LEVEL_CRACK, DIMENSIONAL_CRACK),
            "rift_teleport" => (MIN_LEVEL_RIFT, DIMENSIONAL_RIFT),
            _ => return None,
        };
        if ctx.player_level() < min_level {
            return Some("cod_aden_officer003.htm".to_string());
        }
        ctx.teleport_to(x, y, z);
        None
    }
}
