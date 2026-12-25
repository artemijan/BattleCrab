//! Resident Problem Solver (10786) — port of
//! `dist/game/data/scripts/quests/Q10786_ResidentProblemSolver/`: Shuvann
//! asks an Ertheia at 61–65 to thin out the Fields of Massacre, 150 kills.
//! F176: the start button checks nothing; the port checks race and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10405_kartias_seed::FIELDS_OF_MASSACRE_MONSTERS;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10786_ResidentProblemSolver";

const SHUVANN: i32 = 33867;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_MONSTERS_IN_THE_FIELDS_OF_MASSACRE: i32 = 578611;

pub struct Q10786ResidentProblemSolver;

impl QuestScript for Q10786ResidentProblemSolver {
    fn id(&self) -> i32 {
        10786
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10786_ResidentProblemSolver"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FIELDS_OF_MASSACRE_MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("33867-00.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33867-01.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33867-03.htm" | "33867-04.htm" => {}
            "33867-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33867-08.html" => {
                if ctx.is_started() && ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    if ctx.player_level() >= MIN_LEVEL {
                        ctx.add_exp_and_sp(38226567, 1500);
                    }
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
            "33867-02.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33867-06.html"
            } else {
                "33867-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, count.to_string());
        if count >= 150 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        let count = ctx.get_int(KILL_COUNT_VAR);
        if count > 0 {
            vec![(KILL_MONSTERS_IN_THE_FIELDS_OF_MASSACRE, true, count)]
        } else {
            Vec::new()
        }
    }
}
