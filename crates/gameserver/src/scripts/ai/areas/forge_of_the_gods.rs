use crate::game_loop::quests::{QuestCtx, QuestScript};

const FOG_MOBS: [i32; 16] = [
    22634, 22635, 22636, 22637, 22638, 22639, 22640, 22641, 22642, 22643, 22644, 22645, 22646,
    22647, 22648, 22649,
];

const LAVASAURUSES: [i32; 5] = [18799, 18800, 18801, 18802, 18803];

const MOBCOUNT_BONUS_MIN: i32 = 3;
const BONUS_UPPER: [i32; 5] = [5, 10, 15, 20, 35];
const BONUS_LOWER: [i32; 3] = [5, 10, 15];
const FORGE_BONUS_1: i32 = 20;
const FORGE_BONUS_2: i32 = 40;

const LAVASAURUS_LIFE_TICKS: u64 = 600;

pub struct ForgeOfTheGods;

impl QuestScript for ForgeOfTheGods {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ForgeOfTheGods"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/ForgeOfTheGods"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FOG_MOBS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &LAVASAURUSES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let rand = ctx.roll(100);
        ctx.world.fog_kill_count += 1;
        let count = ctx.world.fog_kill_count;
        let z = ctx
            .world
            .objects
            .get_component::<data::model::components::space::Position>(&ctx.npc)
            .map_or(0, |p| p.z);

        let tiered = |low: i32, high: i32| -> Option<i32> {
            if rand <= FORGE_BONUS_1 {
                Some(low)
            } else if rand <= FORGE_BONUS_2 {
                Some(high)
            } else {
                None
            }
        };
        let mob = if z < -5000 {
            if count > BONUS_LOWER[2] && rand <= FORGE_BONUS_2 {
                Some(LAVASAURUSES[4])
            } else if count > BONUS_LOWER[1] {
                tiered(LAVASAURUSES[4], LAVASAURUSES[3])
            } else if count > BONUS_LOWER[0] {
                tiered(LAVASAURUSES[3], LAVASAURUSES[2])
            } else if count >= MOBCOUNT_BONUS_MIN {
                tiered(LAVASAURUSES[2], LAVASAURUSES[1])
            } else {
                None
            }
        } else {
            if count > BONUS_UPPER[4] && rand <= FORGE_BONUS_2 {
                Some(LAVASAURUSES[1])
            } else if count > BONUS_UPPER[3] {
                tiered(LAVASAURUSES[4], LAVASAURUSES[3])
            } else if count > BONUS_UPPER[2] {
                tiered(LAVASAURUSES[3], LAVASAURUSES[2])
            } else if count > BONUS_UPPER[1] {
                tiered(LAVASAURUSES[2], LAVASAURUSES[1])
            } else if count > BONUS_UPPER[0] {
                tiered(LAVASAURUSES[1], LAVASAURUSES[0])
            } else if count >= MOBCOUNT_BONUS_MIN && rand <= FORGE_BONUS_1 {
                Some(LAVASAURUSES[0])
            } else {
                None
            }
        };
        if let Some(npc_id) = mob {
            ctx.spawn_attacker(npc_id, true);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        // At the end of its life it dies and leaves a corpse rather than
        // despawning.
        let npc = ctx.npc;
        ctx.world.scheduler.schedule(
            ctx.world.tick + LAVASAURUS_LIFE_TICKS,
            crate::game_loop::scheduler::ScheduledTask::NpcSuicide { npc_oid: npc },
        );
    }
}

const ROONEY: i32 = 32049;
const ROONEY_NAME: &str = "Rooney";
const TELEPORT: &str = "TELEPORT";
const TELEPORT_MS: u64 = 60_000;
const ROONEY_LOCATIONS: [(i32, i32, i32); 39] = [
    (175_937, -112_167, -5550),
    (178_896, -112_425, -5860),
    (180_628, -115_992, -6135),
    (183_010, -114_753, -6135),
    (184_496, -116_773, -6135),
    (181_857, -109_491, -5865),
    (178_917, -107_633, -5853),
    (178_804, -110_080, -5853),
    (182_221, -106_806, -6025),
    (186_488, -109_715, -5915),
    (183_847, -119_231, -3113),
    (185_193, -120_342, -3113),
    (188_047, -120_867, -3113),
    (189_734, -120_471, -3113),
    (188_754, -118_940, -3313),
    (190_022, -116_803, -3313),
    (188_443, -115_814, -3313),
    (186_421, -114_614, -3313),
    (185_188, -113_307, -3313),
    (187_378, -112_946, -3313),
    (189_815, -113_425, -3313),
    (189_301, -111_327, -3313),
    (190_289, -109_176, -3313),
    (187_783, -110_478, -3313),
    (185_889, -109_990, -3313),
    (181_881, -109_060, -3695),
    (183_570, -111_344, -3675),
    (182_077, -112_567, -3695),
    (180_127, -112_776, -3698),
    (179_155, -108_629, -3695),
    (176_282, -109_510, -3698),
    (176_071, -113_163, -3515),
    (179_376, -117_056, -3640),
    (179_760, -115_385, -3640),
    (177_950, -119_691, -4140),
    (177_037, -120_820, -4340),
    (181_125, -120_148, -3702),
    (182_212, -117_969, -3352),
    (186_074, -118_154, -3312),
];
const ROONEY_LINES: [i32; 4] = [1_800_882, 1_800_883, 1_800_884, 1_800_885];
const ROONEY_WELCOME: i32 = 1_800_886;

pub(crate) fn spawn_rooney(world: &mut crate::game_loop::world::World) {
    let (x, y, z) = *world.pick(&ROONEY_LOCATIONS);
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, ROONEY, x, y, z, 0) {
        crate::game_loop::npc::introduce_npc(world, oid);
    }
}

/// Script value 0 = idle until a player is seen, 1–4 = a grumble each minute;
/// on the fifth minute he moves.
pub struct Rooney;

impl QuestScript for Rooney {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        ROONEY_NAME
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/ForgeOfTheGods"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[ROONEY]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if ctx.player == 0 || ctx.player != creature || ctx.npc_script_value() != 0 {
            return;
        }
        let npc = ctx.npc;
        ctx.npc_say(ROONEY_WELCOME);
        ctx.add_timer(TELEPORT, TELEPORT_MS, npc, 0);
        ctx.set_npc_script_value(1);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event != TELEPORT || npc == 0 || ctx.npc_location(npc).is_none() {
            return;
        }
        let value = ctx.npc_script_value();
        if let Some(&line) = usize::try_from(value - 1)
            .ok()
            .and_then(|i| ROONEY_LINES.get(i))
        {
            ctx.npc_say(line);
            ctx.set_npc_script_value(value + 1);
            ctx.add_timer(TELEPORT, TELEPORT_MS, npc, 0);
        } else {
            let to = *ctx.pick(&ROONEY_LOCATIONS);
            ctx.npc_teleport(npc, to);
            // After a move he forgets everyone he had seen, near the new spot
            // or not.
            if let Some(seen) = ctx
                .world
                .objects
                .get_component_mut::<data::model::components::space::SeenCreatures>(&npc)
            {
                seen.0.clear();
            }
            ctx.set_npc_script_value(0);
        }
    }
}
