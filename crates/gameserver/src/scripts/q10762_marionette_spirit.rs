//! Marionette Spirit (10762) — port of
//! `dist/game/data/scripts/quests/Q10762_MarionetteSpirit/`: Vorbos wants a
//! Magic Chain Key, which a Marionette Spirit drops seven times in ten.

use super::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10762_MarionetteSpirit";

// NPC
const VORBOS: i32 = 33966;
// Monster
const MARIONETTE_SPIRIT: i32 = 23418;
// Items
const MAGIC_CHAIN_KEY: i32 = 39488;

const MIN_LEVEL: i32 = 34;
const DROP_RATE: i32 = 70;

pub struct Q10762MarionetteSpirit;

impl QuestScript for Q10762MarionetteSpirit {
    fn id(&self) -> i32 {
        10762
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10762_MarionetteSpirit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[MARIONETTE_SPIRIT]
    }
    fn quest_items(&self) -> &[i32] {
        &[MAGIC_CHAIN_KEY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(super::q10761_an_orc_in_love::QUEST_NAME)
        {
            return Some("33966-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33966-02.htm" => {}
            "33966-03.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33966-06.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(896996, 215);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) && DROP_RATE > ctx.roll(100) {
            ctx.give_items(MAGIC_CHAIN_KEY, 1);
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "33966-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33966-04.html"
            } else {
                "33966-05.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        };
        Some(html)
    }
}
