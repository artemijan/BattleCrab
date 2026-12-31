//! The Dark Water Dragons of the Isle of Prayer — port of
//! `ai/areas/IsleOfPrayer/DarkWaterDragon.java`: the shades that come to one's
//! aid, and the poisoned Fafurion Kindred it leaves behind, who must be healed
//! for two minutes while his detractors set upon him.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

const DRAGON: i32 = 22267;
const SHADES: [i32; 2] = [22268, 22269];
const FAFURION_KINDRED: i32 = 18482;
const DETRACTORS: [i32; 2] = [22270, 22271];
const AROUND: [(i32, i32); 4] = [(100, 100), (100, -100), (-100, 100), (-100, -100)];
/// How often the dragon has called for shades.
const CALLS: &str = "calls";

pub struct DarkWaterDragon;

impl QuestScript for DarkWaterDragon {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "DarkWaterDragon"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/IsleOfPrayer"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn attack_npcs(&self) -> &[i32] {
        &[DRAGON]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[DRAGON]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[FAFURION_KINDRED]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let calls = ctx.npc_var_int(CALLS);
        if calls > 1 || (calls == 1 && ctx.npc_hp_ratio() >= 0.5) {
            return;
        }
        ctx.set_npc_var_int(CALLS, calls + 1);
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let target = ctx.killing_playable();
        for (i, (dx, dy)) in AROUND.into_iter().chain([(-150, 150)]).enumerate() {
            let shade = SHADES[(i + calls.to_usize()) % 2];
            if let Some(oid) = ctx.add_spawn(shade, (x + dx, y + dy, z, 0), false, 0, 0) {
                ctx.npc_set_running(oid);
                ctx.npc_add_damage_hate(oid, target, 0.0, 999.0);
                ctx.seed_npc_attack(oid, target);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) {
            ctx.add_spawn(FAFURION_KINDRED, (x, y, z, 0), false, 0, 0);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        for i in 0..4 {
            detractor(ctx, i, 1);
        }
        // Each comes again every 40 seconds, from 2, 4, 8 and 10 seconds on.
        for (i, after) in [2000, 4000, 8000, 10_000].into_iter().enumerate() {
            ctx.add_timer(&format!("DETRACTOR {i}"), after + 40_000, npc, 0);
        }
        ctx.add_repeating_timer("POISON", 3000, npc, 0);
        ctx.add_timer("SAVED", 120_000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if ctx.npc_location(npc).is_none() || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            "POISON" => ctx.npc_reduce_current_hp(npc, 500.0, npc),
            // Java drops the items of NPC 18485 for whoever slew the dragon;
            // the datapack gives that one none.
            "SAVED" => ctx.delete_npc(),
            _ => {
                let i = event.strip_prefix("DETRACTOR ");
                detractor(ctx, i.and_then(|i| i.parse().ok()).unwrap_or(0), 0);
                ctx.add_timer(event, 40_000, npc, 0);
            }
        }
    }
}

fn detractor(ctx: &mut QuestCtx, place: usize, first: usize) {
    if let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) {
        let (dx, dy) = AROUND[place];
        let who = DETRACTORS[(place + first) % 2];
        ctx.add_spawn(who, (x + dx, y + dy, z, 0), false, 40_000, 0);
    }
}
