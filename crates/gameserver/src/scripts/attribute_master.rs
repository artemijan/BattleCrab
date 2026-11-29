//! Svein (`ai/others/AttributeMaster/AttributeMaster.java`): the spirits'
//! master, whose "learn" bypass hands a third-class character of level 76
//! their spirits and grows any seed among them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct AttributeMaster;

const SVEIN: i32 = 34053;

impl QuestScript for AttributeMaster {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AttributeMaster"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/AttributeMaster"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SVEIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SVEIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !event.eq_ignore_ascii_case("learn") {
            return None;
        }
        let page =
            crate::game_loop::character::elemental_spirits::learn_from_svein(ctx.world, ctx.player);
        Some(page.to_string())
    }
}
