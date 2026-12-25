//! Qualifications Of The Seeker (10321) — port of
//! `dist/game/data/scripts/quests/Q10321_QualificationsOfTheSeeker/`:
//! Theodore sends the player on to Shannon.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10321_QualificationsOfTheSeeker";

// NPCs
const SHANNON: i32 = 32974;
const THEODORE: i32 = 32975;

const MAX_LEVEL: i32 = 20;

pub struct Q10321QualificationsOfTheSeeker;

impl QuestScript for Q10321QualificationsOfTheSeeker {
    fn id(&self) -> i32 {
        10321
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10321_QualificationsOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[THEODORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[THEODORE, SHANNON]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() > MAX_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10320_lets_go_to_the_central_square::QUEST_NAME,
            )
        {
            return Some("32975-01a.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32975-03.htm" => {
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
                ctx.tutorial_show_id(11);
                Some(event.to_string())
            }
            "32975-02.htm" => Some(event.to_string()),
            "32974-02.html" if ctx.is_started() => {
                ctx.add_exp_and_sp(360, 6);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let theodore = ctx.npc_id == THEODORE;
        let html = if ctx.is_created() {
            if theodore {
                "32975-01.htm"
            } else {
                "32974-04.html"
            }
        } else if ctx.is_started() {
            if theodore {
                "32975-04.html"
            } else {
                "32974-01.html"
            }
        } else if theodore {
            "32975-05.html"
        } else {
            "32974-03.html"
        };
        Some(html.to_string())
    }
}
