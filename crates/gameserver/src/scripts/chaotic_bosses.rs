//! `ai/bosses/ChaoticBosses`: the Seal of Shillien's daily chaotic boss.
//!
//! Every day at 20:00 any living chaotic boss is removed and one of the four
//! (Chaotic Core, Orfen, Queen Ant, Zaken) spawns at the seal. Its spawn
//! swaps the seal's monsters for that boss's set. The seal's client look
//! follows the boss of the day, sent to every player who enters the seal's
//! zone or its teleport circle. At boot no boss stands; a random boss's
//! monsters are put up.
//!
//! The boss spawn is a `DatabaseSpawnManager` spawn: after a kill the
//! manager brings the same boss back on the spawn's delay.
//!
//! # Java quirks kept
//!
//! - **The respawn delay overflows.** `setRespawnDelay(86400000)` takes
//!   seconds and multiplies by 1000 in `int`, so a killed boss returns after
//!   500,654,080 ms (5 d 19 h 4 min) instead of a day, scaled by the raid
//!   respawn multipliers.
//! - A boss that is dead and waiting to respawn is not removed at 20:00. If
//!   the day's roll picks that same boss, `addNewSpawn` hands back the
//!   waiting spawn and nothing appears that day; the look still changes.
//!   Otherwise the waiting boss comes back later beside the day's boss.
//! - A respawned boss swaps the monster set but not the zone look.
//! - At boot, the constructor's search for a standing boss never finds one:
//!   `DatabaseSpawnManager.load` deletes the bosses' rows, since no spawn
//!   line declares them. The port writes no rows for them, which comes to
//!   the same thing.
//! - The kill removes every *other* standing chaotic boss (there is none
//!   unless a waiting boss came back).

use crate::game_loop::npc::spawn_scripts;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use std::collections::HashMap;

const CHAOTIC_CORE: i32 = 29170;
const CHAOTIC_ORFEN: i32 = 29171;
const CHAOTIC_QUEEN_ANT: i32 = 29172;
const CHAOTIC_ZAKEN: i32 = 29173;
const RAID_BOSSES: [i32; 4] = [
    CHAOTIC_CORE,
    CHAOTIC_ORFEN,
    CHAOTIC_QUEEN_ANT,
    CHAOTIC_ZAKEN,
];

const SEAL_OF_SHILLIEN_ZONE: &str = "aden_2518_001";
const SEAL_OF_SHILLIEN_TELEPORT_ZONE: &str = "Seal of Shillien Teleport";

/// `ExChangeClientEffectInfo.SEAL_OF_SHILLEN_DEFAULT`'s value.
const SEAL_OF_SHILLEN_DEFAULT: i32 = 1;

const RESPAWN_DELAY_MS: u64 = 86_400_000;
/// `Math.max(1, 86400000) * 1000` in `int`.
const OVERFLOWED_RESPAWN_MS: i32 = 86_400_000_i32.wrapping_mul(1000);
const SPAWN_LOCATION: (i32, i32, i32, i32) = (191512, 21855, -3680, 0);

const DAILY_RESET: &str = "DAILY_RESET";
const SCHEDULE_SPAWN: &str = "SCHEDULE_SPAWN";

/// The script's `_zoneEffect` and `DatabaseSpawnManager`'s spawns of the
/// four bosses.
#[derive(Debug)]
pub struct ChaoticBossesState {
    /// The `ExChangeClientEffectInfo(0, 0, value)` value.
    pub zone_effect: i32,
    /// Boss id → its standing NPC, 0 while it waits to respawn.
    pub spawns: HashMap<i32, i32>,
}

impl Default for ChaoticBossesState {
    fn default() -> Self {
        Self {
            zone_effect: SEAL_OF_SHILLEN_DEFAULT,
            spawns: HashMap::new(),
        }
    }
}

/// `ZONE_EFFECTS`: SEAL_OF_SHILLEN_CORE … _ZAKEN.
fn zone_effect_of(boss: i32) -> i32 {
    boss - CHAOTIC_CORE + 2
}

/// `SPAWNS`.
fn monsters_of(boss: i32) -> &'static str {
    match boss {
        CHAOTIC_CORE => "Seal of Shillien Core Monsters",
        CHAOTIC_ORFEN => "Seal of Shillien Orfen Monsters",
        CHAOTIC_QUEEN_ANT => "Seal of Shillien Queen Ant Monsters",
        _ => "Seal of Shillien Zaken Monsters",
    }
}

fn effect_packet(value: i32) -> Vec<u8> {
    crate::network::server_packets::ex_client_effect_info(0, 0, value)
}

fn schedule_spawn_event(boss: i32) -> String {
    format!("{SCHEDULE_SPAWN}_{boss}")
}

/// `stopRespawn`, `deleteSpawn(spawn, true)` and `deleteMe` for every
/// standing chaotic boss that `alive` accepts.
fn remove_standing(ctx: &mut QuestCtx, alive: fn(&QuestCtx, i32) -> bool) {
    for boss in RAID_BOSSES {
        for oid in ctx.world.npcs_with_id(boss).to_vec() {
            if alive(ctx, oid) {
                ctx.world.chaotic_bosses.spawns.remove(&boss);
                ctx.cancel_quest_timers(&schedule_spawn_event(boss));
                ctx.delete_npc_of(oid);
            }
        }
    }
}

/// `spawn.doSpawn()` at the seal.
fn spawn_boss(ctx: &mut QuestCtx, boss: i32) {
    let oid = ctx
        .add_spawn(boss, SPAWN_LOCATION, false, 0, 0)
        .unwrap_or(0);
    ctx.world.chaotic_bosses.spawns.insert(boss, oid);
}

/// The daily task (`onSpawn()` with no NPC).
fn daily_reset(ctx: &mut QuestCtx) {
    remove_standing(ctx, |ctx, oid| {
        !crate::game_loop::helpers::is_alike_dead(ctx.world, oid)
    });
    let boss = RAID_BOSSES[ctx.world.roll(4) as usize];
    let effect = zone_effect_of(boss);
    ctx.world.chaotic_bosses.zone_effect = effect;
    for player in
        crate::game_loop::space::zones::players_in_zone_named(ctx.world, SEAL_OF_SHILLIEN_ZONE)
    {
        crate::game_loop::helpers::send_to_player(ctx.world, player, effect_packet(effect));
    }
    // `addNewSpawn`: a spawn the manager already holds is handed back.
    if !ctx.world.chaotic_bosses.spawns.contains_key(&boss) {
        spawn_boss(ctx, boss);
    }
}

/// `ai/bosses/ChaoticBosses`.
pub struct ChaoticBosses;

impl QuestScript for ChaoticBosses {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ChaoticBosses"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &RAID_BOSSES
    }
    fn spawn_npcs(&self) -> &[i32] {
        &RAID_BOSSES
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &[SEAL_OF_SHILLIEN_ZONE, SEAL_OF_SHILLIEN_TELEPORT_ZONE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        ctx.add_timer(
            DAILY_RESET,
            crate::game_loop::time::delay_to_next(now, 20, 0),
            0,
            0,
        );
        // `getRandom(CHAOTIC_CORE, CHAOTIC_ZAKEN)`, both ends included.
        let boss = CHAOTIC_CORE + ctx.world.roll(CHAOTIC_ZAKEN - CHAOTIC_CORE + 1);
        ctx.world.chaotic_bosses.zone_effect = zone_effect_of(boss);
        spawn_scripts::spawn_template_named(ctx.world, monsters_of(boss));
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == DAILY_RESET {
            ctx.add_timer(DAILY_RESET, RESPAWN_DELAY_MS, 0, 0);
            daily_reset(ctx);
        } else if let Some(boss) = event
            .strip_prefix(SCHEDULE_SPAWN)
            .and_then(|id| id.trim_start_matches('_').parse::<i32>().ok())
        {
            spawn_boss(ctx, boss);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        for boss in RAID_BOSSES {
            spawn_scripts::despawn_template_named(ctx.world, monsters_of(boss));
        }
        spawn_scripts::spawn_template_named(ctx.world, monsters_of(ctx.npc_id));
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killed = ctx.npc;
        remove_standing(ctx, |ctx, oid| !ctx.is_oid_dead(oid));
        // `DatabaseSpawnManager.updateStatus(npc, true)`: the spawn's
        // overflowed delay, scaled and rolled.
        let boss = ctx.npc_id;
        let base = f64::from(OVERFLOWED_RESPAWN_MS);
        let min = (base * ctx.world.cfg.npc.raid_min_respawn_multiplier) as i32;
        let max = (base * ctx.world.cfg.npc.raid_max_respawn_multiplier) as i32;
        let delay = if max > min {
            min + ctx.world.roll(max - min + 1)
        } else {
            min
        };
        if ctx.world.chaotic_bosses.spawns.get(&boss) == Some(&killed) {
            ctx.world.chaotic_bosses.spawns.insert(boss, 0);
            if delay > 0 {
                ctx.add_timer(&schedule_spawn_event(boss), delay as u64, 0, 0);
            }
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        let player = ctx.player;
        if player != 0 {
            let effect = ctx.world.chaotic_bosses.zone_effect;
            crate::game_loop::helpers::send_to_player(ctx.world, player, effect_packet(effect));
        }
    }
}
