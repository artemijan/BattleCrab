//! `ai/areas/ForgeOfTheGods` — kill the forge's monsters fast enough and
//! Lavasauruses erupt out of the corpses, meaner the hotter the streak.
//! The streak counter lives on [`World::fog_kill_count`] and a 15 s
//! `FogRefresh` beat cools it back to zero.
//!
//! `Rooney.java` is here too: the blacksmith of Gather the Flames (617) and
//! How Lavasauruses Are Made (901), whom no spawn list places — the script
//! puts him at one of 39 spots at boot, and he moves on a few minutes after
//! someone finds him.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const FOG_MOBS: [i32; 16] = [
    22634, // Scarlet Stakato Worker
    22635, // Scarlet Stakato Soldier
    22636, // Scarlet Stakato Noble
    22637, // Tepra Scorpion
    22638, // Tepra Scarab
    22639, // Assassin Beetle
    22640, // Mercenary of Destruction
    22641, // Knight of Destruction
    22642, // Lavastone Golem
    22643, // Magma Golem
    22644, // Arimanes of Destruction
    22645, // Balor of Destruction
    22646, // Ashuras of Destruction
    22647, // Lavasillisk
    22648, // Blazing Ifrit
    22649, // Magma Drake
];

/// Newborn → Ancient.
const LAVASAURUSES: [i32; 5] = [18799, 18800, 18801, 18802, 18803];

const MOBCOUNT_BONUS_MIN: i32 = 3;
const BONUS_UPPER: [i32; 5] = [5, 10, 15, 20, 35];
const BONUS_LOWER: [i32; 3] = [5, 10, 15];
const FORGE_BONUS_1: i32 = 20;
const FORGE_BONUS_2: i32 = 40;

/// A spawned Lavasaurus lives 60 s (Java's `"suicide"` timer → `doDie`).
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
        // Java keys the floor off the *spawn line's* z; the corpse's own z
        // serves — the two forge levels sit thousands of units apart.
        let z = ctx
            .world
            .objects
            .get_component::<data::model::components::space::Position>(&ctx.npc)
            .map(|p| p.z)
            .unwrap_or(0);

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
            // Lower forge.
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
            // Upper forge.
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
            // `addDamageHate(killer, 0, 9999)` + ATTACK.
            ctx.spawn_attacker(npc_id, true);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        // The 60 s lifespan, ended by Java's "suicide" event — `doDie(null)`,
        // not a despawn. The difference is visible: a lavasaurus that outlives
        // its minute dies where it stands and leaves a corpse, rather than
        // blinking out in front of whoever was fighting it.
        let npc = ctx.npc;
        ctx.world.scheduler.schedule(
            ctx.world.tick + LAVASAURUS_LIFE_TICKS,
            crate::game_loop::scheduler::ScheduledTask::NpcSuicide { npc_oid: npc },
        );
    }
}

// ---------------------------------------------------------------------------
// Rooney (`ai/areas/ForgeOfTheGods/Rooney.java`)
// ---------------------------------------------------------------------------

const ROONEY: i32 = 32049;
const ROONEY_NAME: &str = "Rooney";
const TELEPORT: &str = "TELEPORT";
const TELEPORT_MS: u64 = 60_000;
/// Where he may stand.
const ROONEY_LOCATIONS: [(i32, i32, i32); 39] = [
    (175937, -112167, -5550),
    (178896, -112425, -5860),
    (180628, -115992, -6135),
    (183010, -114753, -6135),
    (184496, -116773, -6135),
    (181857, -109491, -5865),
    (178917, -107633, -5853),
    (178804, -110080, -5853),
    (182221, -106806, -6025),
    (186488, -109715, -5915),
    (183847, -119231, -3113),
    (185193, -120342, -3113),
    (188047, -120867, -3113),
    (189734, -120471, -3113),
    (188754, -118940, -3313),
    (190022, -116803, -3313),
    (188443, -115814, -3313),
    (186421, -114614, -3313),
    (185188, -113307, -3313),
    (187378, -112946, -3313),
    (189815, -113425, -3313),
    (189301, -111327, -3313),
    (190289, -109176, -3313),
    (187783, -110478, -3313),
    (185889, -109990, -3313),
    (181881, -109060, -3695),
    (183570, -111344, -3675),
    (182077, -112567, -3695),
    (180127, -112776, -3698),
    (179155, -108629, -3695),
    (176282, -109510, -3698),
    (176071, -113163, -3515),
    (179376, -117056, -3640),
    (179760, -115385, -3640),
    (177950, -119691, -4140),
    (177037, -120820, -4340),
    (181125, -120148, -3702),
    (182212, -117969, -3352),
    (186074, -118154, -3312),
];
/// What he says on each minute's beat after the welcome, before he goes.
const ROONEY_LINES: [i32; 4] = [
    1800882, // Hurry hurry
    1800883, // I am not that type of person who stays in one place for a long time
    1800884, // It's hard for me to keep standing like this
    1800885, // Why don't I go that way this time
];
/// "Welcome!"
const ROONEY_WELCOME: i32 = 1800886;

/// The script's constructor: `addSpawn(ROONEY, getRandomEntry(LOCATIONS),
/// false, 0)` once at boot.
pub(crate) fn spawn_rooney(world: &mut crate::game_loop::world::World) {
    let (x, y, z) = ROONEY_LOCATIONS[world.roll(ROONEY_LOCATIONS.len() as i32) as usize];
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, ROONEY, x, y, z, 0) {
        crate::game_loop::npc::introduce_npc(world, oid);
    }
}

/// Rooney's wandering: a player in sight while he idles (script value 0)
/// gets a welcome, then each minute he grumbles (values 1–4) and on the fifth
/// he moves to another of his spots and idles again.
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
        // `!npc.isDecayed()`.
        if event != TELEPORT || npc == 0 || ctx.npc_location(npc).is_none() {
            return;
        }
        let value = ctx.npc_script_value();
        match usize::try_from(value - 1)
            .ok()
            .and_then(|i| ROONEY_LINES.get(i))
        {
            Some(&line) => {
                ctx.npc_say(line);
                ctx.set_npc_script_value(value + 1);
                ctx.add_timer(TELEPORT, TELEPORT_MS, npc, 0);
            }
            None => {
                let to = ROONEY_LOCATIONS[ctx.roll(ROONEY_LOCATIONS.len() as i32) as usize];
                ctx.npc_teleport(npc, to);
                // The teleport's `decayMe`/`spawnMe` forgets everyone he had
                // seen, near the new spot or not.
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
}
