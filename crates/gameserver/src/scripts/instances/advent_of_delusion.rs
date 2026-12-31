//! Advent of Delusion (instance template 211) — port of
//! `dist/game/data/scripts/instances/AdventOfDelusion/`: Casca sends the
//! player against the bloody vein of [`crate::scripts::quests::q10376_bloody_good_time`],
//! whose kill the quest itself counts, and lets them out.
//!
//! F237: the buttons moved the quest at any step, and the way in did so
//! even when the door stayed shut.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CASCA: i32 = 32139;
const TEMPLATE_ID: i32 = 211;
const GODDARD: (i32, i32, i32) = (147_725, -56517, -2780);
const QUEST: &str = "Q10376_BloodyGoodTime";

pub struct AdventOfDelusion;

impl QuestScript for AdventOfDelusion {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "AdventOfDelusion"
    }
    fn html_dir(&self) -> &'static str {
        "instances/AdventOfDelusion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CASCA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CASCA]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match (event, ctx.other_quest_cond(QUEST)) {
            ("enterInstance", 2 | 3) => {
                if ctx.enter_instance(TEMPLATE_ID).is_some() {
                    ctx.with_other_quest(QUEST, |quest| quest.set_cond(3, false));
                }
            }
            ("exitInstance", 4) => {
                if ctx.player_instance() == 0 {
                    ctx.teleport_to(GODDARD.0, GODDARD.1, GODDARD.2);
                } else {
                    ctx.leave_instance_to(GODDARD);
                }
                ctx.with_other_quest(QUEST, |quest| quest.set_cond(5, false));
            }
            _ => {}
        }
        None
    }
}
