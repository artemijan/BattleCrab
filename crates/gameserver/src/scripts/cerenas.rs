//! Cerenas — port of `ai/areas/TownOfGoddard/Cerenas`: hands a Noblesse
//! Tiara to whoever finished Noblesse, Soul Testing and has none.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CERENAS: i32 = 31281;
const NOBLESSE_TIARA: i32 = 7694;

pub struct Cerenas;

impl QuestScript for Cerenas {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Cerenas"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TownOfGoddard/Cerenas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CERENAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CERENAS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "tiara" {
            return None;
        }
        if !ctx.other_quest_completed("Q10369_NoblesseSoulTesting") {
            return Some("31281-01.html".into());
        }
        if ctx.quest_items_count(NOBLESSE_TIARA) > 0 {
            return Some("31281-02.html".into());
        }
        ctx.give_items(NOBLESSE_TIARA, 1);
        None
    }
}
