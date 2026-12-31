use crate::game_loop::quests::{QuestCtx, QuestScript};

use crate::scripts::VILLAGE_MASTERS as NPCS;

const MENU: &str = "9001-01.htm";
const NEED_CLAN: &str = "9001-04.htm";
/// Only these pages are served: the event names the page.
const PAGES: [&str; 3] = [MENU, "9001-02.htm", "9001-03.htm"];

pub struct AllianceMaster;

impl QuestScript for AllianceMaster {
    fn id(&self) -> i32 {
        -1 // -1: a script, not a quest, so it is never listed.
    }

    fn name(&self) -> &'static str {
        "AllianceMaster"
    }

    fn html_dir(&self) -> &'static str {
        "village_master/AllianceMaster"
    }

    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some(MENU.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // The menu opens without a clan; every other page needs one.
        if event != MENU && !ctx.has_clan() {
            return Some(NEED_CLAN.to_string());
        }
        PAGES.contains(&event).then(|| event.to_string())
    }
}
