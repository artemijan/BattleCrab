//! 30 Day Search Operation (926) — port of
//! `dist/game/data/scripts/quests/Q00926_30DaySearchOperation/`: A hundred
//! spirit fragments of the dimensional wanderers for Beloa, daily, between 95
//! and 102. F176 on the start button. F237: the reward button paid at any
//! step.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{MaxLevel, MinLevel},
    DONE_FOR_TODAY, NO_QUEST, StartRule, TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;

const BELOA: i32 = 34227;
const WANDERING_OF_DIMENSION: i32 = 23755;
const LOST_SOUL_DIMENSION: i32 = 23757;
const ROAMING_VENGEANCE: i32 = 23759;
const SPIRIT_FRAGMENTS: i32 = 46785;
const BELOAS_SUPPLY_ITEMS: i32 = 47043;
const REMNANT_OF_THE_RIFT: i32 = 46787;
const MIN_LEVEL: i32 = 95;
const MAX_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34227-00.html"),
    (MaxLevel(MAX_LEVEL), NO_QUEST),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "34227-01.htm"),
    (ANY, At(1), "34227-05.html"),
    (ANY, Started, "34227-06.html"),
];

pub struct Q0092630DaySearchOperation;

impl QuestScript for Q0092630DaySearchOperation {
    fn id(&self) -> i32 {
        926
    }

    fn name(&self) -> &'static str {
        "Q00926_30DaySearchOperation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00926_30DaySearchOperation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            WANDERING_OF_DIMENSION,
            LOST_SOUL_DIMENSION,
            ROAMING_VENGEANCE,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[SPIRIT_FRAGMENTS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34227-02.htm" | "34227-03.htm" => {}
            "34227-04.htm" => {
                ctx.accept_quest()?;
            }
            "34227-07.html" if ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL => {
                ctx.give_items(REMNANT_OF_THE_RIFT, 1);
                ctx.give_items(BELOAS_SUPPLY_ITEMS, 1);
                ctx.add_exp_and_sp(1_507_592_779, 3_618_222);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 1, (SPIRIT_FRAGMENTS, 100, 1.0), true);
    }
}
