//! Quieting the Storm (10757) — port of
//! `dist/game/data/scripts/quests/Q10757_QuietingTheStorm/`: Pio wants five
//! Wind Vortexes and one Giant or Immense Windima.

use super::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10757_QuietingTheStorm";

// NPC
const PIO: i32 = 33963;
// Monsters
const VORTEX: i32 = 23417;
const GIANT_WINDIMA: i32 = 23419;
const IMMENSE_WINDIMA: i32 = 23420;

const MIN_LEVEL: i32 = 24;
const VORTEX_COUNT_VAR: &str = "VortexKillCount";
const WINDIMA_COUNT_VAR: &str = "WindimaKillCount";
const IMMENSE_WINDIMA_OR_GIANT_WINDIMA: i32 = 575711;

pub struct Q10757QuietingTheStorm;

impl QuestScript for Q10757QuietingTheStorm {
    fn id(&self) -> i32 {
        10757
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10757_QuietingTheStorm"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[VORTEX, GIANT_WINDIMA, IMMENSE_WINDIMA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(super::q10756_an_interdimensional_draft::QUEST_NAME)
        {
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
                    ctx.add_exp_and_sp(808754, 151);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    /// Any Windima after the first only re-sets the count to 1.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let mut vortex = ctx.get_int(VORTEX_COUNT_VAR);
        let mut windima = ctx.get_int(WINDIMA_COUNT_VAR);
        if ctx.npc_id == VORTEX {
            if vortex < 5 {
                vortex += 1;
                ctx.set_var(VORTEX_COUNT_VAR, vortex.to_string());
            }
        } else if windima != 1 {
            windima += 1;
            ctx.set_var(WINDIMA_COUNT_VAR, windima.to_string());
        }
        if vortex >= 5 && windima >= 1 {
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

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let mut log = Vec::new();
        if ctx.is_cond(1) {
            let vortex = ctx.get_int(VORTEX_COUNT_VAR);
            if vortex > 0 {
                log.push((VORTEX, false, vortex));
            }
            if ctx.get_int(WINDIMA_COUNT_VAR) == 1 {
                log.push((IMMENSE_WINDIMA_OR_GIANT_WINDIMA, true, 1));
            }
        }
        log
    }
}
