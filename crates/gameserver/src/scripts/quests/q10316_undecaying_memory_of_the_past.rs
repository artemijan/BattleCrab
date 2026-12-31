//! Undecaying Memory of the Past (10316) — port of
//! `dist/game/data/scripts/quests/Q10316_UndecayingMemoryOfThePast/`: Opera
//! wants Spezion put back to sleep. F217.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10312_abandoned_gods_creature::choose_gift;
use crate::scripts::quests::q10315_to_the_prison_of_darkness::QUEST_NAME as PRISON_OF_DARKNESS;

pub const QUEST_NAME: &str = "Q10316_UndecayingMemoryOfThePast";

const OPERA: i32 = 32946;
const SPEZION: i32 = 25779;
const MIN_LEVEL: i32 = 90;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32946-00.htm"),
    (Finished(PRISON_OF_DARKNESS), "32946-00a.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32946-01.htm"),
    (ANY, At(1), "32946-06.html"),
    (ANY, Started, "32946-07.html"),
    (ANY, Completed, "Complete.html"),
];

pub struct Q10316UndecayingMemoryOfThePast;

impl QuestScript for Q10316UndecayingMemoryOfThePast {
    fn id(&self) -> i32 {
        10316
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10316_UndecayingMemoryOfThePast"
    }
    fn start_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SPEZION]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32946-02.htm" | "32946-03.htm" | "32946-04.htm" => {}
            "32946-08.html" if ctx.is_cond(2) => {}
            "32946-05.htm" => {
                ctx.accept_quest()?;
            }
            _ => {
                let buttons = ["material", "enchant", "pouch"];
                choose_gift(ctx, event, buttons, (54_093_924, 12_982))?;
                return Some("32946-09.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near_npc(ctx, false);
    }
}
