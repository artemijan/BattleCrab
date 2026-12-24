//! An Interdimensional Draft (10756) — port of
//! `dist/game/data/scripts/quests/Q10756_AnInterdimensionalDraft/`: Pio at
//! Windy Hill wants thirty Unworldly Winds off the wind monsters.

use super::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10756_AnInterdimensionalDraft";

// NPC
const PIO: i32 = 33963;
// Monsters
const MONSTERS: [i32; 8] = [
    20078, // Whispering Wind
    21023, // Sobbing Wind
    21024, // Babbling Wind
    21025, // Giggling Wind
    21026, // Singing Wind
    23414, // Windima
    23415, // Windima Feri
    23416, // Windima Resh
];
// Items
const UNWORLDLY_WIND: i32 = 39493;

const MIN_LEVEL: i32 = 20;
const DROP_RATE: f64 = 0.7;

pub struct Q10756AnInterdimensionalDraft;

impl QuestScript for Q10756AnInterdimensionalDraft {
    fn id(&self) -> i32 {
        10756
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10756_AnInterdimensionalDraft"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[UNWORLDLY_WIND]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA || ctx.player_level() < MIN_LEVEL {
            return Some("33963-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33963-01.htm" | "33963-02.htm" | "33963-03.htm" | "33963-04.htm" => {}
            "33963-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33963-08.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(267479, 41);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.give_item_randomly_without_npc(UNWORLDLY_WIND, 1, 30, DROP_RATE, true)
        {
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "33963-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33963-06.html"
            } else {
                "33963-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        };
        Some(html)
    }
}
