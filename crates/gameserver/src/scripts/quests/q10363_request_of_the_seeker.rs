//! Request Of The Seeker (10363) — port of
//! `dist/game/data/scripts/quests/Q10363_RequestOfTheSeeker/`: Nagel wants 15
//! Husk Distribution Reports from the Crawlers and Kraphers of exploration
//! area 2; Celin pays.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, Levels},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10363_RequestOfTheSeeker";

// NPCs
const NAGEL: i32 = 33450;
const CELIN: i32 = 33451;
/// Crawler, Krapher.
const MONSTERS: [i32; 2] = [22991, 22996];

// Items
const WOODEN_HELMET: i32 = 43;
const HUSK_DISTRIBUTION_REPORT: i32 = 47606;

const MIN_LEVEL: i32 = 11;
const MAX_LEVEL: i32 = 20;
const TOP_CENTER: i32 = 2;
const USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_2: i32 = 536_233;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "33450-07.html"),
    (
        Finished(super::q10362_certification_of_the_seeker::QUEST_NAME),
        "33450-07.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (NAGEL, Created, "33450-01.htm"),
    (NAGEL, Started, "33450-04.html"),
    (CELIN, At(2), "33451-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10363RequestOfTheSeeker;

impl QuestScript for Q10363RequestOfTheSeeker {
    fn id(&self) -> i32 {
        10363
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10363_RequestOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAGEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAGEL, CELIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[HUSK_DISTRIBUTION_REPORT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33450-02.htm" | "33450-02a.htm" => Some(event.to_string()),
            "33450-03.htm" => {
                ctx.accept_quest()?;
                ctx.send_screen_message_npc_string(
                    USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_2,
                    TOP_CENTER,
                    10000,
                );
                Some(event.to_string())
            }
            "33451-02.html" if ctx.is_cond(2) => {
                ctx.give_items(WOODEN_HELMET, 1);
                ctx.add_exp_and_sp(70000, 13);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 1, (HUSK_DISTRIBUTION_REPORT, 15, 0.8), true);
    }
}
