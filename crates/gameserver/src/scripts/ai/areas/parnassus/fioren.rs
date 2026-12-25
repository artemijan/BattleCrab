//! Fioren — port of `ai/areas/Parnassus/Fioren`: plays Balok's story.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const FIOREN: i32 = 33044;
/// `Movie.SI_BARLOG_STORY`.
const SI_BARLOG_STORY: i32 = 106;

pub struct Fioren;

impl QuestScript for Fioren {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Fioren"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/Parnassus/Fioren"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "startMovie" {
            ctx.play_movie(ctx.player, SI_BARLOG_STORY);
        }
        None
    }
}
