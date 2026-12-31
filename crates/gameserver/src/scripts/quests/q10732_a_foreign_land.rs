//! A Foreign Land (10732) — port of
//! `dist/game/data/scripts/quests/Q10732_AForeignLand/`: Ertheia's first
//! quest. Navari sends the player to Gereth.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{MaxLevel, Race},
    StartRule, TalkPage,
    When::{Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10732_AForeignLand";

const NAVARI: i32 = 33931;
const GERETH: i32 = 33932;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
/// `ExShowUsm.ERTHEIA_FIRST_QUEST`.
const ERTHEIA_FIRST_QUEST_USM: i32 = 14;

/// Who may take the quest.
const START: &[StartRule] = &[(Race(ERTHEIA), ""), (MaxLevel(MAX_LEVEL), "33931-00.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (NAVARI, Created, "33931-01.htm"),
    (NAVARI, Started, "33931-04.html"),
    (GERETH, Started, "33932-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10732AForeignLand;

impl QuestScript for Q10732AForeignLand {
    fn id(&self) -> i32 {
        10732
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10732_AForeignLand"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAVARI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAVARI, GERETH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33931-02.htm" => {}
            "33931-03.htm" => {
                if ctx.accept_quest()? {
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                ctx.show_usm(ERTHEIA_FIRST_QUEST_USM);
            }
            "33932-02.html" => {
                if ctx.is_started() {
                    ctx.tutorial_show_id(9);
                    ctx.add_exp_and_sp(90, 2);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
