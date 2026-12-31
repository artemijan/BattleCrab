use crate::game_loop::quests::{QuestCtx, QuestScript};

use crate::scripts::VILLAGE_MASTERS as NPCS;

const LEADER_REQUIRED: [(&str, &str); 4] = [
    ("9000-03.htm", "9000-03-no.htm"),
    ("9000-04.htm", "9000-04-no.htm"),
    ("9000-05.htm", "9000-05-no.htm"),
    ("9000-07.htm", "9000-07-no.htm"),
];

/// Only these pages are served: the page name comes from the client.
const PAGES: [&str; 7] = [
    "9000-01.htm",
    "9000-02.htm",
    "9000-04.htm",
    "9000-05.htm",
    "9000-06.htm",
    "9000-06a.htm",
    "9000-07.htm",
];

pub struct ClanMaster;

impl QuestScript for ClanMaster {
    fn id(&self) -> i32 {
        -1 // -1: a script, not a quest, so never in the QuestList or the choosers.
    }

    fn name(&self) -> &'static str {
        "ClanMaster"
    }

    fn html_dir(&self) -> &'static str {
        "village_master/ClanMaster"
    }

    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("9000-01.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some((_, no)) = LEADER_REQUIRED.iter().find(|(page, _)| *page == event)
            && !ctx.is_clan_leader()
        {
            return Some(no.to_string());
        }
        PAGES.contains(&event).then(|| event.to_string())
    }
}
