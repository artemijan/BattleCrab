//! Statues — port of `ai/areas/GardenOfGenesis/Statues`: each of the garden's
//! three statues calls its keeper once every 15 minutes; the dead keeper
//! leaves the Blessing of Garden behind.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const STATUE_1: i32 = 33138; // Genesis Angel Statue
const STATUE_2: i32 = 33139; // Fountain of Genesis
const STATUE_3: i32 = 33140; // Genesis Goddess Statue
const STATUES: [i32; 3] = [STATUE_1, STATUE_2, STATUE_3];
/// Angel Statue Keeper, Fountain Keeper, Goddess Statue Keeper.
const KEEPERS: [i32; 3] = [23038, 23039, 23040];
const BUFF_NPC: i32 = 19073; // Genesis Transparent
const REWARD_BUFF: (i32, i32) = (14200, 1); // Blessing of Garden
const LOCS: [(i32, i32, i32, i32); 3] = [
    (210049, 119367, -1352, 0),
    (217785, 110621, -1344, 0),
    (217792, 118844, -1760, 0),
];
const FUNCTION_REUSE: &str = "FUNCTION_REUSE";
const REUSE_MS: u64 = 900_000;

pub struct Statues;

impl QuestScript for Statues {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Statues"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfGenesis/Statues"
    }

    fn start_npcs(&self) -> &[i32] {
        &STATUES
    }

    fn talk_npcs(&self) -> &[i32] {
        &STATUES
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &STATUES
    }

    fn kill_npcs(&self) -> &[i32] {
        &KEEPERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "fight" {
            return None;
        }
        let which = STATUES.iter().position(|&id| id == ctx.npc_id)?;
        if ctx.npc_script_value() != 0 {
            return Some(format!("{}-no.html", ctx.npc_id));
        }
        ctx.set_npc_script_value(1);
        ctx.add_timer(FUNCTION_REUSE, REUSE_MS, ctx.npc, 0);
        if let Some(keeper) = ctx.add_spawn(KEEPERS[which], LOCS[which], false, REUSE_MS, 0) {
            ctx.npc_attack_desire(keeper, ctx.player);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == FUNCTION_REUSE {
            ctx.set_npc_script_value(0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(buff_npc) = ctx.spawn_near_npc(BUFF_NPC, false) else {
            return;
        };
        ctx.schedule_despawn(buff_npc, 5000);
        ctx.npc_set_invul(buff_npc, true);
        ctx.npc_do_cast(buff_npc, buff_npc, REWARD_BUFF);
    }
}
