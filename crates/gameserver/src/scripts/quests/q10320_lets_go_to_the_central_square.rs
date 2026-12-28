//! Let's Go To The Central Square (10320) — port of
//! `dist/game/data/scripts/quests/Q10320_LetsGoToTheCentralSquare/`, the first
//! step of Talking Island's newbie chain.
//!
//! Pantheon sends the player to Theodore in the central square.
//!
//! Not ported on purpose: Java flags a new non-Ertheia character
//! (`TI_presentation_movie`) and plays the island's presentation movie (101 /
//! 102) on the first walk into the square's zone (200034). Nothing in the
//! quest depends on it.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10320_LetsGoToTheCentralSquare";

// NPCs
const PANTHEON: i32 = 32972;
const THEODORE: i32 = 32975;

const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

pub struct Q10320LetsGoToTheCentralSquare;

impl QuestScript for Q10320LetsGoToTheCentralSquare {
    fn id(&self) -> i32 {
        10320
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10320_LetsGoToTheCentralSquare"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PANTHEON, THEODORE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() > MAX_LEVEL {
            return Some("32972-01a.html".to_string());
        }
        if ctx.player_race() == ERTHEIA {
            return Some("32972-01b.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32972-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                ctx.tutorial_show_id(9);
                Some(event.to_string())
            }
            "32972-02.htm" => Some(event.to_string()),
            "32975-02.html" if ctx.is_started() => {
                ctx.add_exp_and_sp(84, 5);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let pantheon = ctx.npc_id == PANTHEON;
        let html = if ctx.is_created() {
            if pantheon {
                "32972-01.htm"
            } else {
                "32975-04.html"
            }
        } else if ctx.is_started() {
            if pantheon {
                "32972-04.html"
            } else {
                "32975-01.html"
            }
        } else if pantheon {
            "32972-05.html"
        } else {
            "32975-03.html"
        };
        Some(html.to_string())
    }
}
