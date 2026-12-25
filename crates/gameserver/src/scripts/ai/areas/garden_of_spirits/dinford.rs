//! Dinford — port of `ai/areas/GardenOfSpirits/Dinford`: the Unworldly
//! Visitors' trader, with two faction shops behind `menu_select`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const DINFORD: i32 = 34236;

pub struct Dinford;

impl QuestScript for Dinford {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Dinford"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfSpirits/Dinford"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let voice = if ctx.roll(10) < 5 {
            "Npcdialog1.dinfod_faction_1"
        } else {
            "Npcdialog1.dinfod_faction_2"
        };
        ctx.play_voice(voice);
        Some("34236.html".into())
    }

    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        matches!(
            event,
            "34236.html"
                | "34236-01.html"
                | "34236-02.html"
                | "34236-03.html"
                | "34236-04.html"
                | "34236-05.html"
        )
        .then(|| event.into())
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask == -303 && matches!(reply, 2178 | 2179) {
            ctx.show_multisell(reply);
        }
    }
}
