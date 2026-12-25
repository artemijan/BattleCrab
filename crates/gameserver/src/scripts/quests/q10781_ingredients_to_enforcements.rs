//! Ingredients to Enforcements (10781) — port of
//! `dist/game/data/scripts/quests/Q10781_IngredientsToEnforcements/`, the
//! Ertheia counterpart of 10399: Bacon's eighty wind spirit fragments.
//!
//! F176: Bacon's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10399_the_alphabet_of_the_giants::STAKATO_AND_LAIKEL;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10781_IngredientsToEnforcements";

const BACON: i32 = 33846;
const WIND_SPIRIT_FRAGMENT: i32 = 39721;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

pub struct Q10781IngredientsToEnforcements;

impl QuestScript for Q10781IngredientsToEnforcements {
    fn id(&self) -> i32 {
        10781
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10781_IngredientsToEnforcements"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &STAKATO_AND_LAIKEL
    }
    fn quest_items(&self) -> &[i32] {
        &[WIND_SPIRIT_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("33846-00.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33846-01.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10780_a_weakened_barrier::QUEST_NAME))
            .then(|| "33846-01.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33846-03.htm" | "33846-04.htm" => {}
            "33846-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33846-08.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(19688585, 914);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33846-02.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33846-06.html"
            } else {
                "33846-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        if ctx.quest_items_count(WIND_SPIRIT_FRAGMENT) < 80 {
            ctx.give_items(WIND_SPIRIT_FRAGMENT, 1);
            if ctx.quest_items_count(WIND_SPIRIT_FRAGMENT) >= 80 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
