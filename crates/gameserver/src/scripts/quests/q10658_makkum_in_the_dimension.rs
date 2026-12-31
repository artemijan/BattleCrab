//! Makkum In The Dimension (10658) — port of
//! `dist/game/data/scripts/quests/Q10658_MakkumInTheDimension/`: Makkum's
//! death in the Dimensional Rift for Lias, for one of six pieces of a set,
//! once, from 100 after "100 Day Subjugation Operation" with a hundred traces
//! of the dimension. F176 on the start button. F237: the reward was named by
//! the client and could be any item. The instance (`dimension_makkum`) moves
//! the quest on.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, Holds, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIAS: i32 = 34265;
const DIMENSIONAL_TRACES: i32 = 47511;
const MIN_LEVEL: i32 = 100;

/// The six prizes on Lias' page.
const PRIZES: std::ops::RangeInclusive<i32> = 47505..=47510;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34265-00.htm"),
    (
        Finished("Q00928_100DaySubjugationOperation"),
        "34265-00.htm",
    ),
    (Holds(DIMENSIONAL_TRACES, 100), "34265-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34265-01.htm"),
    (ANY, At(1), "34265-05.html"),
    (ANY, Started, "34265-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10658MakkumInTheDimension;

impl QuestScript for Q10658MakkumInTheDimension {
    fn id(&self) -> i32 {
        10658
    }

    fn name(&self) -> &'static str {
        "Q10658_MakkumInTheDimension"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10658_MakkumInTheDimension"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIAS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34265-02.htm" | "34265-03.htm" => {}
            "34265-04.htm" => {
                ctx.accept_quest()?;
            }
            other if ctx.is_cond(2) => {
                let prize: i32 = other.strip_prefix("giveReward_")?.parse().ok()?;
                if !PRIZES.contains(&prize) {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(4_303_647_428, 10_328_753);
                ctx.take_items(DIMENSIONAL_TRACES, -1);
                ctx.exit_quest(false, true);
                return Some("34265-07.html".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
