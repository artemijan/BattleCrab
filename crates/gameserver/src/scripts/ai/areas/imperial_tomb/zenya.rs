//! Zenya — port of `ai/areas/ImperialTomb/Zenya`: sends level 80 players
//! into the Imperial Tomb.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ZENYA: i32 = 32140;
const IMPERIAL_TOMB: (i32, i32, i32) = (183_400, -81208, -5323);
const MIN_LEVEL: i32 = 80;

pub struct Zenya;

impl QuestScript for Zenya {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Zenya"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/ImperialTomb/Zenya"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_level() < MIN_LEVEL {
            "32140-3.html"
        } else {
            "32140.html"
        };
        Some(page.into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32140.html" | "32140-1.html" | "32140-2.html" | "32140-4.html" => Some(event.into()),
            "teleport" => {
                let (x, y, z) = IMPERIAL_TOMB;
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}
