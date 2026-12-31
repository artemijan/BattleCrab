//! Go to the Pastureland (19) — port of
//! `dist/game/data/scripts/quests/Q00019_GoToThePastureland/`: Vladimir
//! sends a level-82 player with a veal to Tunatun at the Beast Farm. F176:
//! the start button checked nothing and gave another veal on every press;
//! the port checks level and state. F205: Tunatun's reward button paid
//! whoever held the quest's meat, started or not; the port pays only on
//! the quest.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00019_GoToThePastureland";

const VLADIMIR: i32 = 31302;
const TUNATUN: i32 = 31537;
const VEAL: i32 = 15532;
const YOUNG_WILD_BEAST_MEAT: i32 = 7547;
const MIN_LEVEL: i32 = 82;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "31302-03.html")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (VLADIMIR, Created, "31302-01.html"),
    (VLADIMIR, Started, "31302-04.html"),
    (VLADIMIR, Completed, ALREADY_COMPLETED),
    (TUNATUN, At(1), "31537-01.html"),
];

pub struct Q00019GoToThePastureland;

impl QuestScript for Q00019GoToThePastureland {
    fn id(&self) -> i32 {
        19
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00019_GoToThePastureland"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VLADIMIR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VLADIMIR, TUNATUN]
    }
    fn quest_items(&self) -> &[i32] {
        &[VEAL, YOUNG_WILD_BEAST_MEAT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if event.eq_ignore_ascii_case("31302-02.htm") {
            // J, fixed: Java's re-press gives another veal.
            if ctx.accept_quest()? {
                ctx.give_items(VEAL, 1);
            }
        } else if event.eq_ignore_ascii_case("31537-02.htm") {
            if !ctx.is_started() {
                return None;
            }
            if ctx.quest_items_count(YOUNG_WILD_BEAST_MEAT) > 0 {
                ctx.give_adena(50000, true);
                ctx.add_exp_and_sp(136_766, 59);
                ctx.exit_quest(false, true);
            } else if ctx.quest_items_count(VEAL) > 0 {
                ctx.give_adena(299_928, true);
                ctx.add_exp_and_sp(1_456_218, 349);
                ctx.exit_quest(false, true);
            } else {
                return Some("31537-03.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
