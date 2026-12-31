//! Break Through Crisis (10877) — port of
//! `dist/game/data/scripts/quests/Q10877_BreakThroughCrisis/`: ten pages of
//! the Hunters Guild's bestiary for Arcturus' certificate, once, from 103
//! while Lionel's fourth test is on. F176 on the start button. F237: who had
//! too few pages got no answer.

use crate::game_loop::quests::tables::{
    Cond::{Begun, Holds, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ARCTURUS: i32 = 34267;
const LIONEL_HUNTERS_LIST_PART_4: (i32, i64) = (47829, 1);
const ARCTURUS_CERTIFICATE: i32 = 47833;
const MIN_LEVEL: i32 = 103;
const BESTIARY_PAGES_NEEDED: i32 = 10;

/// The cards of `MonsterBook.xml` with the Hunters Guild's mark.
const CARDS: [std::ops::RangeInclusive<i32>; 3] = [64..=103, 108..=125, 135..=138];
fn ready(ctx: &QuestCtx) -> bool {
    CARDS
        .into_iter()
        .flatten()
        .filter(|card| ctx.player_var_int(&format!("MONSTER_BOOK_KILLS_{card}"), 0) > 0)
        .count()
        >= BESTIARY_PAGES_NEEDED as usize
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34267-00.html"),
    (Begun("Q10873_ExaltedReachingAnotherLevel"), "34267-00.html"),
    (Holds(LIONEL_HUNTERS_LIST_PART_4.0, 1), "34267-00.html"),
];

pub struct Q10877BreakThroughCrisis;

impl QuestScript for Q10877BreakThroughCrisis {
    fn id(&self) -> i32 {
        10877
    }

    fn name(&self) -> &'static str {
        "Q10877_BreakThroughCrisis"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10877_BreakThroughCrisis"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ARCTURUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ARCTURUS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34267-02.htm" | "34267-03.htm" => {}
            "34267-04.html" => {
                // Java's case: the page, and a start, while the hunter's list is held
                // (J, fixed: a re-press starts nothing again).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                } else if ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_4.0) == 0 {
                    return None;
                }
            }
            "34267-07.html" if ctx.is_cond(1) && ready(ctx) => {
                ctx.set_cond(2, false);
            }
            "34267-08.html" if ctx.is_cond(2) && ready(ctx) => {
                ctx.add_exp_and_sp(34_471_245_000, 634_471_244);
                ctx.give_items(ARCTURUS_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34267-01.htm",
            (_, 2) if ctx.is_started() => "34267-07.html",
            (_, _) if ctx.is_started() && ready(ctx) => "34267-06.html",
            (_, _) if ctx.is_started() => "34267-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
