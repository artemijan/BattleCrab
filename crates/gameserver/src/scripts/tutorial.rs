//! `ai/others/Tutorial/Tutorial.java` — Salvation's first-login tutorial
//! window. A character whose `TUTORIAL` variable is 0 (unset reads 0) gets the
//! intro page 26 s after logging in; pressing its "Talk with Pantheon" button
//! (`bypass -h chat_window`) sets the variable to 1, closes the window and,
//! half a second later, shows the client's tutorial step 1 with its voice.
//!
//! F21: Java's `onPlayerCreate` only skips writing `TUTORIAL = 0` when
//! `DisableTutorial` is set, and the login check reads an unset variable as 0,
//! so the setting changed nothing. Here the login hook itself is skipped.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// Java `TUTORIAL_VAR`.
pub const TUTORIAL_VAR: &str = "TUTORIAL";
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
/// The `ThreadPool.schedule` delays.
const INTRO_DELAY_MS: u64 = 26_000;
const STEP_DELAY_MS: u64 = 500;

const INTRO_TIMER: &str = "TUTORIAL_INTRO";
const STEP_TIMER: &str = "TUTORIAL_STEP";

pub struct Tutorial;

impl QuestScript for Tutorial {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Tutorial"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Tutorial"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn handles_global_events(&self) -> bool {
        true
    }

    /// `onPlayerLogin`.
    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.world.cfg.character.disable_tutorial || ctx.is_in_category("ALLOWED_BALTHUS_CLASSES")
        {
            return;
        }
        if ctx.player_var_int(TUTORIAL_VAR, 0) == 0 {
            ctx.start_quest_timer_on(INTRO_TIMER, INTRO_DELAY_MS, 0);
        }
    }

    /// `onPlayerBypass`.
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        if command == "chat_window" {
            ctx.start_quest_timer_on(STEP_TIMER, STEP_DELAY_MS, 0);
            ctx.set_player_var_int(TUTORIAL_VAR, 1);
            ctx.tutorial_close_html();
        }
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        match name {
            INTRO_TIMER => {
                ctx.tutorial_show_html_file(if ctx.player_race() == ERTHEIA {
                    "tutorial_01_ertheia.html"
                } else {
                    "tutorial_01.html"
                });
                ctx.tutorial_show_id(5);
            }
            STEP_TIMER => {
                ctx.tutorial_show_id(1);
                ctx.play_unplaced_voice("tutorial_voice_006");
            }
            _ => {}
        }
    }
}
