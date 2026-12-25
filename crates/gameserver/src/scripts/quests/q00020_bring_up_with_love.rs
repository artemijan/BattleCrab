//! Bring Up With Love (20) — port of
//! `dist/game/data/scripts/quests/Q00020_BringUpWithLove/`: Tunatun, from
//! 82, asks for a Jewel of Innocence; taming a Beast Farm animal on the
//! quest has a 5% chance to give one
//! ([`check_jewel_of_innocence`], called by
//! [`crate::scripts::ai::areas::beast_farm`]), and Tunatun trades it for a Water Crystal.
//! F176: the start button checked nothing; the port checks level and state.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00020_BringUpWithLove";

const TUNATUN: i32 = 31537;
const WATER_CRYSTAL: i32 = 9553;
const INNOCENCE_JEWEL: i32 = 15533;
const MIN_LEVEL: i32 = 82;

pub struct Q00020BringUpWithLove;

/// Java `checkJewelOfInnocence(player)`: the tamer, on the quest at cond 1
/// and without a jewel, gets one 5% of the time. `ctx` is this quest's
/// context for the tamer.
pub fn check_jewel_of_innocence(ctx: &mut QuestCtx) {
    if ctx.has_qs()
        && ctx.is_started()
        && ctx.is_cond(1)
        && ctx.quest_items_count(INNOCENCE_JEWEL) == 0
        && ctx.roll(100) < 5
    {
        ctx.give_items(INNOCENCE_JEWEL, 1);
        ctx.set_cond(2, true);
    }
}

impl QuestScript for Q00020BringUpWithLove {
    fn id(&self) -> i32 {
        20
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00020_BringUpWithLove"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31537-13.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31537-02.htm" | "31537-03.htm" | "31537-04.htm" | "31537-05.htm" | "31537-06.htm"
            | "31537-07.htm" | "31537-08.htm" | "31537-09.htm" | "31537-10.htm"
            | "31537-12.htm" => {}
            "31537-11.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31537-16.html" => {
                if !ctx.is_cond(2) || ctx.quest_items_count(INNOCENCE_JEWEL) == 0 {
                    return None;
                }
                ctx.give_items(WATER_CRYSTAL, 1);
                ctx.take_items(INNOCENCE_JEWEL, -1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "31537-01.htm"
        } else if ctx.is_cond(2) && ctx.quest_items_count(INNOCENCE_JEWEL) > 0 {
            "31537-15.html"
        } else if ctx.is_cond(1) || ctx.is_cond(2) {
            "31537-14.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }
}
