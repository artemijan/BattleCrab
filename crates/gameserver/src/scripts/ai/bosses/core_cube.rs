use crate::game_loop::npc::bosses::core_boss::TELEPORT_CUBE;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Core;

impl QuestScript for Core {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Core"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Core"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("899099.html".to_string())
    }
}
