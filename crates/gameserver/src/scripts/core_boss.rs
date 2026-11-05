//! `ai/bosses/Core`: Core in Cruma Tower.
//!
//! Core is a stationary generator (`setImmobilized`) guarded by 19
//! script-spawned raid minions — ten Death Knights, five Doom Wraiths and
//! four Susceptors at fixed posts. A minion killed while Core lives comes
//! back a minute later where it fell. Core's first hit plays the two intro
//! lines (remembered across restarts in `Core_Attacked`), later hits a rare
//! taunt. On death: the three shutdown lines, two Teleportation Cubics for 15
//! minutes, the minions cleared 20 s later, and the respawn window from
//! `GrandBoss.ini`; a respawned Core appears at his fixed point.
//!
//! # Java quirks kept
//!
//! - The cubics' page uses the generic `teleport OTHER` bypass, so the
//!   script's own `TELEPORT floor3` / `TELEPORT ground` events and the
//!   legacy `spawn_minion` event are unreachable. Ported anyway.
//! - `Core_Attacked` is written by `onSave`; here it is written on each
//!   change, which leaves the same value behind at any shutdown.
//! - The minions are spawned in Java's `HashMap` order (Doom Wraiths,
//!   Susceptors, Death Knights).
//! - **Core also brings his template's 17 `Privates`** (3 Doom Wraiths, 4
//!   Susceptors, 10 Death Knights): `addSpawn` runs `Spawn.initializeNpc`,
//!   which spawns a master's minion list. So 36 guards stand around him; the
//!   privates follow the stock minion rules (respawn with the master's
//!   schedule, deleted when he dies), the 19 script ones the rules above.

use std::collections::HashMap;

use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;
use crate::model::components::combat::Immobilized;

const CORE: i32 = 29006;
const DEATH_KNIGHT: i32 = 29007;
const DOOM_WRAITH: i32 = 29008;
const SUSCEPTOR: i32 = 29011;
const TELEPORT_CUBE: i32 = 899099;

const MINION_RESPAWN_DELAY_MS: u64 = 60_000;
const MINION_DESPAWN_DELAY_MS: u64 = 20_000;
const TELEPORT_CUBE_DESPAWN_MS: u64 = 900_000;
const CRUMA_ENTRANCE: (i32, i32, i32) = (17253, 114232, -3440);
const CRUMA_CORE_FLOOR3: (i32, i32, i32) = (17719, 115590, -6584);
const CORE_DEFAULT_SPAWN: (i32, i32, i32, i32) = (17726, 108915, -6480, 0);

const A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED: i32 = 1000001;
const INTRUDER_REMOVAL_SYSTEM_INITIATED: i32 = 1000002;
const REMOVING_INTRUDERS: i32 = 1000003;
const A_FATAL_ERROR_HAS_OCCURRED: i32 = 1000004;
const SYSTEM_IS_BEING_SHUT_DOWN: i32 = 1000005;
/// `NpcStringId.EMPTY`.
const EMPTY: i32 = 18568;

const CORE_ATTACKED: &str = "Core_Attacked";
const SPAWN_MINION_PREFIX: &str = "spawn_minion_";

/// `MINION_SPAWN_POINTS`, in the order Java's `HashMap` iterates it.
const MINION_SPAWN_POINTS: [(i32, &[(i32, i32, i32)]); 3] = [
    (
        DOOM_WRAITH,
        &[
            (17113, 110970, -6648),
            (17496, 110880, -6648),
            (18061, 110990, -6648),
            (18384, 110698, -6648),
            (17993, 111458, -6584),
        ],
    ),
    (
        SUSCEPTOR,
        &[
            (17297, 111470, -6584),
            (17893, 110198, -6648),
            (17706, 109423, -6488),
            (17849, 109388, -6480),
        ],
    ),
    (
        DEATH_KNIGHT,
        &[
            (17191, 109298, -6488),
            (17564, 109548, -6488),
            (17855, 109552, -6488),
            (18280, 109202, -6488),
            (18784, 109253, -6488),
            (18059, 108314, -6488),
            (17300, 108444, -6488),
            (17148, 110071, -6648),
            (18318, 110077, -6648),
            (17726, 110391, -6648),
        ],
    ),
];

/// The script's statics.
#[derive(Debug, Default)]
pub struct CoreState {
    /// `_minions`.
    pub minions: Vec<i32>,
    /// `_pendingRespawns`: respawn id → (npc id, location).
    pub pending_respawns: HashMap<i32, (i32, (i32, i32, i32))>,
    /// `_respawnIdGenerator`.
    pub respawn_id: i32,
    /// `_firstAttacked`.
    pub first_attacked: bool,
}

fn set_first_attacked(ctx: &mut QuestCtx, value: bool) {
    ctx.world.core.first_attacked = value;
    global_vars::set(ctx.world, CORE_ATTACKED, value);
}

fn status(ctx: &QuestCtx) -> Option<i32> {
    grand_boss::status(ctx.world, CORE)
}

/// `addSpawn(...).asAttackable()` + `setIsRaidMinion(true)` + `_minions.add`.
fn spawn_minion(ctx: &mut QuestCtx, npc_id: i32, (x, y, z): (i32, i32, i32), heading: i32) {
    if let Some(minion) = ctx.add_spawn(npc_id, (x, y, z, heading), false, 0, 0) {
        ctx.world
            .objects
            .add_components(&minion, crate::game_loop::npc::minions::RaidMinion);
        ctx.world.core.minions.push(minion);
    }
}

fn spawn_boss(ctx: &mut QuestCtx, core: i32) {
    grand_boss::add_boss(ctx.world, CORE, core);
    grand_boss::roar(ctx.world, core, "BS01_A");
    for (npc_id, points) in MINION_SPAWN_POINTS {
        for &loc in points {
            spawn_minion(ctx, npc_id, loc, 0);
        }
    }
    ctx.world.core.pending_respawns.clear();
    ctx.world.core.respawn_id = 0;
}

fn unlock(ctx: &mut QuestCtx) {
    let Some(core) = ctx.add_spawn(CORE, CORE_DEFAULT_SPAWN, false, 0, 0) else {
        return;
    };
    grand_boss::set_status(ctx.world, CORE, grand_boss::ALIVE);
    spawn_boss(ctx, core);
}

/// `ai/bosses/Core/Core`.
pub struct Core;

const KILL_IDS: [i32; 4] = [CORE, DEATH_KNIGHT, DOOM_WRAITH, SUSCEPTOR];

impl QuestScript for Core {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Core"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Core"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TELEPORT_CUBE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_IDS
    }
    fn attack_npcs(&self) -> &[i32] {
        &[CORE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[CORE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        ctx.world.core.first_attacked = false;
        let Some(row) = ctx.world.grand_bosses.get(&CORE).cloned() else {
            return;
        };
        if row.status == grand_boss::DEAD {
            let remaining = row.respawn_time - ctx.world.now_millis();
            if remaining > 0 {
                ctx.start_quest_timer_for("core_unlock", remaining as u64, 0, 0, false);
            } else {
                unlock(ctx);
            }
        } else {
            if global_vars::get_bool(ctx.world, CORE_ATTACKED, false) {
                ctx.world.core.first_attacked = true;
            }
            if let Some(core) = ctx.add_spawn(
                CORE,
                (row.loc_x, row.loc_y, row.loc_z, row.heading),
                false,
                0,
                0,
            ) {
                grand_boss::restore_hp_mp(ctx.world, CORE, core);
                spawn_boss(ctx, core);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some(id) = event.strip_prefix(SPAWN_MINION_PREFIX) {
            match id.parse::<i32>() {
                Ok(id) => {
                    let data = ctx.world.core.pending_respawns.remove(&id);
                    if let Some((npc_id, loc)) = data
                        && status(ctx) == Some(grand_boss::ALIVE)
                    {
                        spawn_minion(ctx, npc_id, loc, 0);
                    }
                }
                Err(_) => {
                    tracing::warn!("Core: Failed to parse minion respawn id from event '{event}'.")
                }
            }
        } else if event == "core_unlock" {
            unlock(ctx);
        } else if event == "spawn_minion" {
            let npc = ctx.npc;
            if npc != 0
                && let Some((x, y, z, heading)) = ctx.npc_location(npc)
            {
                let npc_id = ctx.npc_id;
                spawn_minion(ctx, npc_id, (x, y, z), heading);
            }
        } else if event == "despawn_minions" {
            let minions = std::mem::take(&mut ctx.world.core.minions);
            for minion in minions {
                crate::game_loop::npc::despawn_npc_by_oid(ctx.world, minion);
            }
            ctx.world.core.pending_respawns.clear();
            ctx.world.core.respawn_id = 0;
        } else if event.starts_with("TELEPORT") && ctx.player != 0 {
            let split: Vec<&str> = event.split(' ').collect();
            if split.len() >= 2 {
                let player = ctx.player;
                match split[1] {
                    "floor3" => {
                        let (x, y, z) = CRUMA_CORE_FLOOR3;
                        crate::game_loop::combat::death::teleport_player(
                            ctx.world, player, x, y, z,
                        );
                    }
                    "ground" => {
                        let (x, y, z) = CRUMA_ENTRANCE;
                        crate::game_loop::combat::death::teleport_player(
                            ctx.world, player, x, y, z,
                        );
                    }
                    other => tracing::warn!(
                        "Core: Unknown teleport destination '{other}' in event '{event}'."
                    ),
                }
            } else {
                tracing::warn!("Core: TELEPORT event missing destination token: '{event}'.");
            }
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.world.core.first_attacked {
            if ctx.world.roll(100) == 0 {
                ctx.npc_say_of(npc, REMOVING_INTRUDERS);
            }
        } else {
            set_first_attacked(ctx, true);
            ctx.npc_say_of(npc, A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED);
            ctx.npc_say_of(npc, INTRUDER_REMOVAL_SYSTEM_INITIATED);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == CORE {
            grand_boss::roar(ctx.world, npc, "BS02_D");
            ctx.npc_say_of(npc, A_FATAL_ERROR_HAS_OCCURRED);
            ctx.npc_say_of(npc, SYSTEM_IS_BEING_SHUT_DOWN);
            ctx.npc_say_of(npc, EMPTY);
            set_first_attacked(ctx, false);
            ctx.add_spawn(
                TELEPORT_CUBE,
                (16502, 110165, -6394, 0),
                false,
                TELEPORT_CUBE_DESPAWN_MS,
                0,
            );
            ctx.add_spawn(
                TELEPORT_CUBE,
                (18948, 110166, -6397, 0),
                false,
                TELEPORT_CUBE_DESPAWN_MS,
                0,
            );
            grand_boss::set_status(ctx.world, CORE, grand_boss::DEAD);
            let window = ctx.world.cfg.grand_boss.core;
            let delay = grand_boss::respawn_delay_ms(ctx.world, window);
            let at = ctx.world.now_millis() + delay;
            tracing::info!("Core will respawn at: {at}");
            ctx.start_quest_timer_for("core_unlock", delay.max(0) as u64, 0, 0, false);
            grand_boss::set_respawn_time(ctx.world, CORE, at);
            ctx.start_quest_timer_for("despawn_minions", MINION_DESPAWN_DELAY_MS, 0, 0, false);
            for i in 0..ctx.world.core.respawn_id {
                ctx.cancel_timer(&format!("{SPAWN_MINION_PREFIX}{i}"), 0, 0);
            }
            ctx.world.core.pending_respawns.clear();
            ctx.world.core.respawn_id = 0;
            ctx.cancel_quest_timers("spawn_minion");
        } else if status(ctx) == Some(grand_boss::ALIVE)
            && let Some(idx) = ctx.world.core.minions.iter().position(|&m| m == npc)
        {
            ctx.world.core.minions.remove(idx);
            let id = ctx.world.core.respawn_id;
            ctx.world.core.respawn_id += 1;
            if let Some((x, y, z, _)) = ctx.npc_location(npc) {
                let npc_id = ctx.npc_id;
                ctx.world
                    .core
                    .pending_respawns
                    .insert(id, (npc_id, (x, y, z)));
            }
            ctx.start_quest_timer_for(
                &format!("{SPAWN_MINION_PREFIX}{id}"),
                MINION_RESPAWN_DELAY_MS,
                0,
                0,
                false,
            );
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.world.objects.add_components(&npc, Immobilized);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
