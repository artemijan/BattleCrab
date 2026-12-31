//! The client can send any bypass: only the three harmonies count as a choice.

use crate::game_loop::olympiad::stadium::OLYMPIAD_BUFFER;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills;

pub struct OlyBuffer;

const NPCS: &[i32] = &[OLYMPIAD_BUFFER];

const KNIGHT: i32 = 14744;
const WARRIOR: i32 = 14745;
const WIZARD: i32 = 14746;
const MELODIES: [i32; 4] = [14738, 14739, 14740, 14741];

const DELETE_DELAY_MS: u64 = 5000;

impl QuestScript for OlyBuffer {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "OlyBuffer"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OlyBuffer"
    }
    fn start_npcs(&self) -> &[i32] {
        NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.npc_script_value() == 0).then(|| "olympiad_master001.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let harmony = match event {
            "guardian" => KNIGHT,
            "berserker" => WARRIOR,
            "magician" => WIZARD,
            _ => return None,
        };
        let (npc, player) = (ctx.npc, ctx.player);
        for skill_id in MELODIES.into_iter().chain([harmony]) {
            if let Some(skill) = skills::skill_by_id(ctx.world, skill_id, 1) {
                skills::cast::trigger_cast(ctx.world, npc, player, skill);
            }
        }
        if ctx.npc_script_value() == 0 {
            ctx.set_npc_script_value(1);
            ctx.schedule_despawn(npc, DELETE_DELAY_MS);
        }
        Some("olympiad_master003.htm".to_string())
    }
}
