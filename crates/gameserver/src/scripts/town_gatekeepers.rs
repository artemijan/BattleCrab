//! The town gatekeepers — port of `dist/game/data/scripts/ai/others/
//! TownGatekeepers.java`: talking to one opens the client's teleport window
//! instead of a chat page.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct TownGatekeepers;

const GATEKEEPERS: &[i32] = &[
    30080, // Giran
    30848, // Aden
    30059, // Dion
    30177, // Oren
    30256, // Gludio
    30320, // Gludin
    30233, // Hunters
    31275, // Goddard
    30006, // Talking Island
    30146, // Elven Village
    30134, // Dark Elven Village
    30540, // Dwarven Village
    34112, // Kamael Village
    34213, // Sylph Village
    34404, // Assassin Hideout
    34459, // High Elf Village
    34559, // Warg Settlement
    34637, // Crow Village
];

impl QuestScript for TownGatekeepers {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TownGatekeepers"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TownGatekeepers"
    }
    fn start_npcs(&self) -> &[i32] {
        GATEKEEPERS
    }
    fn talk_npcs(&self) -> &[i32] {
        GATEKEEPERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        GATEKEEPERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.show_teleport_ui();
        None
    }
}
