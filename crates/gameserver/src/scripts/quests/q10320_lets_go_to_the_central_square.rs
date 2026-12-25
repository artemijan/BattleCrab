//! Let's Go To The Central Square (10320) — port of
//! `dist/game/data/scripts/quests/Q10320_LetsGoToTheCentralSquare/`, the first
//! step of Talking Island's newbie chain.
//!
//! Pantheon sends the player to Theodore in the central square. A new
//! non-Ertheia character is flagged (`TI_presentation_movie`) at creation;
//! the first walk into the square's movie zone plays the island's
//! presentation, the "quest accepted" cut when the quest is under way.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10320_LetsGoToTheCentralSquare";

// NPCs
const PANTHEON: i32 = 32972;
const THEODORE: i32 = 32975;

/// `TALKING_ISLAND_PRESENTATION_MOVIE_ZONE`.
const MOVIE_ZONE: i32 = 200034;
/// `Movie.SI_ILLUSION_01_QUE` / `SI_ILLUSION_02_QUE`.
const SI_ILLUSION_01_QUE: i32 = 101;
const SI_ILLUSION_02_QUE: i32 = 102;

const MAX_LEVEL: i32 = 20;
const MOVIE_VAR: &str = "TI_presentation_movie";
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

/// `onPlayerCreate` (`ON_PLAYER_CREATE`, global): the variables a new
/// character of `race` starts with.
pub fn on_player_create(race: i32) -> Vec<(String, String)> {
    if race == ERTHEIA {
        Vec::new()
    } else {
        vec![(MOVIE_VAR.to_string(), "true".to_string())]
    }
}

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
    fn enter_zone_ids(&self) -> &[i32] {
        &[MOVIE_ZONE]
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

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if ctx.player != creature || ctx.player_var(MOVIE_VAR).as_deref() != Some("true") {
            return;
        }
        if ctx.player_level() <= MAX_LEVEL {
            let movie = if ctx.has_qs() && ctx.is_started() {
                SI_ILLUSION_02_QUE
            } else {
                SI_ILLUSION_01_QUE
            };
            ctx.play_movie(creature, movie);
        }
        ctx.unset_player_var(MOVIE_VAR);
    }
}
