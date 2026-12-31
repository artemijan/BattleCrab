//! Leaders Grace (10876) — port of
//! `dist/game/data/scripts/quests/Q10876_LeadersGrace/`: fifty special fish
//! stews and eighty R-grade gemstones for Santiago's certificate, once, from
//! 103 while Lionel's fourth test is on. F176 on the start button. F237: every
//! gemstone of the player's was taken, as the quest's own. Nothing gives the
//! stew, in Java either: its recipe is missing.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Begun, Holds, MinLevel},
    StartRule, TalkPage,
    When::{Completed, Created, Meets, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const SANTIAGO: i32 = 34138;
const SPECIAL_FISH_STEW: i32 = 47887;
const R_GRADE_GEMSTONE: i32 = 19440;
const LIONEL_HUNTERS_LIST_PART_4: (i32, i64) = (47829, 1);
const SANTIAGO_CERTIFICATE: i32 = 47832;
const ELCYUM_CRYSTAL: i32 = 36514;
const MIN_LEVEL: i32 = 103;

const STEWS: i64 = 50;
const GEMSTONES: i64 = 80;
fn ready(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(SPECIAL_FISH_STEW) >= STEWS
        && ctx.quest_items_count(R_GRADE_GEMSTONE) >= GEMSTONES
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34138-00.htm"),
    (Begun("Q10873_ExaltedReachingAnotherLevel"), "34138-00.htm"),
    (Holds(LIONEL_HUNTERS_LIST_PART_4.0, 1), "34138-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34138-01.htm"),
    (ANY, Meets(ready), "34138-06.html"),
    (ANY, Started, "34138-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10876LeadersGrace;

impl QuestScript for Q10876LeadersGrace {
    fn id(&self) -> i32 {
        10876
    }

    fn name(&self) -> &'static str {
        "Q10876_LeadersGrace"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10876_LeadersGrace"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SANTIAGO]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SANTIAGO]
    }

    fn quest_items(&self) -> &[i32] {
        &[SPECIAL_FISH_STEW]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34138-02.htm" | "34138-03.htm" => {}
            "34138-04.html" => {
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
            "34138-07.html" if ctx.is_cond(1) => {
                if !ready(ctx) {
                    return Some("34138-05.html".to_string());
                }
                ctx.take_items(SPECIAL_FISH_STEW, STEWS);
                ctx.take_items(R_GRADE_GEMSTONE, GEMSTONES);
                ctx.give_items(ELCYUM_CRYSTAL, 1);
                ctx.give_items(SANTIAGO_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
