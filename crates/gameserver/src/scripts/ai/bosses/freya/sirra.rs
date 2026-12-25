//! Sirra's first page — port of
//! `dist/game/data/scripts/ai/bosses/Freya/Sirra/`: in the Ice Queen's
//! Castle she offers the door, then the way in once it has closed
//! ([`crate::scripts::ai::bosses::freya::ice_queens_castle_battle`]); elsewhere she introduces herself.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::bosses::freya::ice_queens_castle_battle::{TEMPLATE_EASY, TEMPLATE_HARD};

const SIRRA: i32 = 32762;

pub struct FreyaSirra;

impl QuestScript for FreyaSirra {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Sirra"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Freya/Sirra"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SIRRA]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        let waiting = ctx.instance_status(world) == 0;
        let page = match ctx.instance_template(world) {
            TEMPLATE_EASY if waiting => "32762-easy.html",
            TEMPLATE_EASY => "32762-easyfight.html",
            TEMPLATE_HARD if waiting => "32762-hard.html",
            TEMPLATE_HARD => "32762-hardfight.html",
            _ => "32762.html",
        };
        Some(page.to_string())
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
}
