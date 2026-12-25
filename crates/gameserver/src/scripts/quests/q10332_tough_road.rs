//! Tough Road (10332) — port of `dist/game/data/scripts/quests/Q10332_ToughRoad/`:
//! after Start of Fate, Pa'agrio Lord Kakai sends the player to Bathis.
//!
//! The first walk into the Ruins of Ye Sagira exit zone (12016) by a player
//! who could take the quest plays `SI_ILLUSION_04_QUE` once, and 11 s later
//! "Pa'agrio Lord Kakai is calling for you."

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10332_ToughRoad";

// NPCs
const KAKAI: i32 = 30565;
const BATHIS: i32 = 30332;

const MIN_LEVEL: i32 = 20;
const MAX_LEVEL: i32 = 40;
const ZONE_ID: i32 = 12016;
const MOVIE_VAR: &str = "Q10332_MOVIE";
/// `Movie.SI_ILLUSION_04_QUE`.
const SI_ILLUSION_04_QUE: i32 = 107;
const PA_AGRIO_LORD_KAKAI_IS_CALLING_FOR_YOU: i32 = 1811225;
const TOP_CENTER: i32 = 2;
const ERTHEIA: i32 = 6;

pub struct Q10332ToughRoad;

impl QuestScript for Q10332ToughRoad {
    fn id(&self) -> i32 {
        10332
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10332_ToughRoad"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KAKAI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KAKAI, BATHIS]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[ZONE_ID]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("30565-05.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "30565-04.html") {
            return Some(html);
        }
        if !ctx.other_quest_completed(crate::scripts::quests::q10331_start_of_fate::QUEST_NAME) {
            return Some("30565-04.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30332-02.html" => Some(event.to_string()),
            "30565-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "30332-03.html" if ctx.is_cond(1) => {
                ctx.add_exp_and_sp(42250, 20);
                ctx.exit_quest(false, true);
                ctx.unset_player_var(MOVIE_VAR);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    /// The `SCREEN_MSG` timer: Java's `onEvent` shows it only while the
    /// player still has no quest state.
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == "SCREEN_MSG" && !ctx.has_qs() {
            ctx.send_screen_message_npc_string(
                PA_AGRIO_LORD_KAKAI_IS_CALLING_FOR_YOU,
                TOP_CENTER,
                10000,
            );
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.npc_id == KAKAI {
            html = if ctx.is_created() {
                "30565-01.htm"
            } else if ctx.is_started() {
                "30565-06.html"
            } else {
                "30565-03.html"
            }
            .to_string();
        } else if ctx.is_started() {
            html = "30332-01.html".to_string();
        } else if ctx.is_completed() {
            html = "30332-04.html".to_string();
        }
        Some(html)
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if ctx.player != creature {
            return;
        }
        let level = ctx.player_level();
        if (!ctx.has_qs() || ctx.is_created())
            && (MIN_LEVEL..=MAX_LEVEL).contains(&level)
            && ctx.other_quest_completed(crate::scripts::quests::q10331_start_of_fate::QUEST_NAME)
            && ctx.player_var(MOVIE_VAR).as_deref() != Some("true")
        {
            ctx.set_player_var(MOVIE_VAR, "true");
            ctx.play_movie(creature, SI_ILLUSION_04_QUE);
            ctx.start_quest_timer_on("SCREEN_MSG", 11_000, 0);
        }
    }
}
