//! `ai/bosses/Antharas`: the Essence Antharas, a weekly open-field fight
//! outside the old lair, and `AntharasEntrance`, the vortex emitter at the
//! Dragon Valley entrance.
//!
//! **The fight.** Every Sunday at 20:00 Antharas spawns at
//! [`ANTHARAS_LOC`] in the form for the current stage (1–3, a global variable
//! that rises with each kill and resets when he outlives his hour). He is
//! invulnerable while any of his eight eggs stands; each egg killed calls a
//! Tarask Dragon of the same stage onto its killer. At 21:00 he leaves if
//! still alive. On death Herphah appears at the body for 20 minutes and hands
//! the killer's command channel (or party, or the killer alone) a reward of
//! item 96350 — 1, 5 or 10 by stage, at most 200 claims.
//!
//! **Combat AI.** A three-slot threat table (Java's `_attacker1..3` statics)
//! fed by the shared [`weighted_damage`] ladder, then a skill ladder by HP
//! band. The regeneration self-buff is re-cast each minute by HP band.
//!
//! **Herphah** (34241) also stands by the lair entrance (`DragonValey.xml`):
//! her vortex offers five teleports around the arena at level 85+ while
//! Antharas is up.
//!
//! # Java quirks kept
//!
//! - **The fight runs every day, not only Sunday.** `calcMillisToAntharasEnd`
//!   has its day-of-week check commented out, so a boot before 21:00 with
//!   status ALIVE spawns him (and a boot after 21:00 marks him DEAD). Only the
//!   respawn timer itself waits for Sunday.
//! - **The lair zone (70050) is the wrong zone.** It is the old underground
//!   lair (z −8380…−4880); the Essence arena is on the surface. So
//!   `DESPAWN_MINIONS` and `ABORT_FIGHT` find nobody, the kill's `BS01_D` sound
//!   reaches nobody, and the Tarask Dragons are left to their own despawn
//!   timers.
//! - **Eggs never move.** They are immobilized, so `SYNCHRONIZE_EGG_POSITION`'s
//!   move order is always refused; an egg only follows Antharas when it loses
//!   line of sight to him, by teleporting onto his position.
//! - **The threat table is script-wide.** Java keeps it in statics, so it
//!   survives the boss's death and carries into the next stage's spawn.
//!   Ties between slots 1 and 2 go to slot 2 (`h1 > h2`, else `h2 > 0`).
//! - **The tail sweep and the curse test a world angle** (see
//!   [`angle_between`]), not where Antharas faces.
//! - **`RESPAWN_ANTHARAS`, `DESPAWN_MINIONS` and `ABORT_FIGHT` are
//!   unreachable**: they need a null NPC and a player, and only the
//!   `//grandboss` admin command would pass that, which fails first on the
//!   script's missing `getAI`. They are ported anyway.
//! - **`teleToLocation(..., true)`** always scatters by
//!   `MaxOffsetOnTeleport`, whatever `OffsetOnTeleportEnabled` says; Java's
//!   100-try loop that keeps the scattered spot in sight is not ported.
//! - An entity that has left the world counts as dead here. In Java a
//!   decayed corpse still reads `isDead()`, but so does nothing else that is
//!   gone, so a deleted living egg would count as alive there.

use std::collections::HashSet;

use crate::game_loop::npc::bosses::{boss_threat, grand_boss};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;
use crate::model::components::combat::{CoreAiDisabled, Immobilized, NoReturnToSpawn};
use crate::network::server_packets as sp;
use crate::world::World;

/// `{Antharas, Tarask Dragon}` per stage.
const STAGES_NPCS: [[i32; 2]; 3] = [[29151, 29148], [29152, 29149], [29153, 29150]];
const ANTHARAS_CLIENT_ID: i32 = 29068;
const ANTHARAS_EGG_ID: i32 = 18654;
const ANTHARAS_EGG_COUNT: usize = 8;

const ANTH_JUMP: i32 = 4106;
const ANTH_TAIL: i32 = 4107;
const ANTH_FEAR: i32 = 4108;
const ANTH_DEBUFF: i32 = 4109;
/// The only skill cast at level 2.
const ANTH_MOUTH: (i32, i32) = (4110, 2);
const ANTH_BREATH: i32 = 4111;
const ANTH_NORM_ATTACK: i32 = 4112;
const ANTH_NORM_ATTACK_EX: i32 = 4113;
const ANTH_REGEN_1: i32 = 4125;
const ANTH_REGEN_2: i32 = 4239;
const ANTH_REGEN_3: i32 = 4240;
const ANTH_REGEN_4: i32 = 4241;
const ANTH_FEAR_SHORT: i32 = 5092;
const ANTH_METEOR: i32 = 5093;

/// `NoRestartZone` 70050, the old lair.
const ZONE: i32 = 70050;
const ANTHARAS_STAGE: &str = "ANTHARAS_STAGE";
const ANTHARAS_PREVIOUS_STAGE: &str = "ANTHARAS_PREVIOUS_STAGE";

const HERPHAH: i32 = 34241;
const OUTSIDE_HERPHAH_LOC: (i32, i32) = (125675, 116869);
const GIRAN_LOC: (i32, i32, i32) = (83386, 148014, -3400);
const ANTHARAS_LOC: (i32, i32, i32, i32) = (125787, 126452, -3952, 48000);
const RESPAWN_HOUR: i64 = 20;
const FIGHT_DURATION: i64 = 3_600_000;
const HERPHAH_DESPAWN_MS: u64 = 20 * 60 * 1000;
const REWARD_ITEM: i32 = 96350;
const REWARD_LIMIT: i32 = 200;
/// `NpcStringId.THE_EVIL_EARTH_DRAGON_ANTHARAS_HAS_BEEN_DEFEATED_BY_BRAVE_HEROES`.
const DEFEATED_MSG: i32 = 901900150;

/// `AntharasEntrance`.
const ENTRANCE_ZONE: &str = "giran_2321_001";
const ENTRANCE_EMITTER_ID: i32 = 23210002;

/// The script's statics.
#[derive(Debug)]
pub struct AntharasState {
    /// `_antharas`.
    pub antharas: Option<i32>,
    /// `_attacker1..3` / `_attackerHate1..3`; an oid of 0 is Java's null.
    pub attackers: [(i32, i32); 3],
    /// `_eggs`.
    pub eggs: [Option<i32>; ANTHARAS_EGG_COUNT],
    /// `UNCLAIMED_REWARDS`.
    pub unclaimed: HashSet<i32>,
    /// `_claimedRewardsCount`.
    pub claimed: i32,
    /// `_rewardsStage`.
    pub rewards_stage: i32,
}

impl Default for AntharasState {
    fn default() -> Self {
        Self {
            antharas: None,
            attackers: [(0, 0); 3],
            eggs: [None; ANTHARAS_EGG_COUNT],
            unclaimed: HashSet::new(),
            claimed: 0,
            rewards_stage: -1,
        }
    }
}

fn is_antharas_id(npc_id: i32) -> bool {
    STAGES_NPCS.iter().any(|s| s[0] == npc_id)
}

fn is_antharas_minion_id(npc_id: i32) -> bool {
    STAGES_NPCS.iter().any(|s| s[1] == npc_id)
}

fn npc_id_of(world: &World, oid: i32) -> i32 {
    crate::game_loop::npc::npc_template(world, oid).map_or(0, |t| t.id)
}

/// `isDead()`; an entity no longer in the world counts as dead.
fn is_dead(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
        .is_none_or(|v| v.dead)
}

/// `_antharas != null && !_antharas.isDead()`.
fn live_antharas(world: &World) -> Option<i32> {
    world.antharas.antharas.filter(|&oid| !is_dead(world, oid))
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, ANTHARAS_CLIENT_ID).unwrap_or(-1)
}

fn set_status(world: &mut World, status: i32) {
    grand_boss::set_status(world, ANTHARAS_CLIENT_ID, status);
}

/// `setRespawn`: the stat set's `respawn_time`, now + `delay`.
fn set_respawn(world: &mut World, delay: i64) {
    let now = world.now_millis();
    if let Some(b) = world.grand_bosses.get_mut(&ANTHARAS_CLIENT_ID) {
        b.respawn_time = now + delay;
    }
}

fn stage(world: &World) -> i32 {
    global_vars::get_i64(world, ANTHARAS_STAGE, 1) as i32
}

fn set_stage(world: &mut World, stage: i32) {
    global_vars::set(world, ANTHARAS_STAGE, stage.min(3));
}

/// The stage Antharas last spawned at (for restoring HP across a restart).
fn previous_spawn_stage(world: &World) -> i32 {
    global_vars::get_i64(world, ANTHARAS_PREVIOUS_STAGE, 0) as i32
}

fn set_previous_spawn_stage(world: &mut World, stage: i32) {
    global_vars::set(world, ANTHARAS_PREVIOUS_STAGE, stage.min(3));
}

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

/// `calcMillisToAntharasEnd`: today 20:00 plus the hour, minus now; never
/// negative. No day-of-week check (see the module quirks).
pub(crate) fn millis_to_end(now: i64) -> i64 {
    let today = now - now.rem_euclid(DAY_MS);
    (today + RESPAWN_HOUR * HOUR_MS + FIGHT_DURATION - now).max(0)
}

/// `scheduleNextRespawn`'s search: the first Sunday 20:00 strictly after
/// `now`. Epoch day 0 was a Thursday, so Sunday is `(day + 4) % 7 == 0`.
pub(crate) fn next_respawn_at(now: i64) -> i64 {
    let day = now.div_euclid(DAY_MS);
    (0..8)
        .map(|i| day + i)
        .find(|d| (d + 4).rem_euclid(7) == 0 && d * DAY_MS + RESPAWN_HOUR * HOUR_MS > now)
        .map(|d| d * DAY_MS + RESPAWN_HOUR * HOUR_MS)
        .expect("a Sunday within eight days")
}

fn ms(delay: i64) -> u64 {
    delay.max(0) as u64
}

/// `startQuestTimer`: a no-op while one with the same name, NPC and player is
/// pending.
fn start_quest_timer(ctx: &mut QuestCtx, event: &str, delay: u64, npc: i32) {
    if !ctx.has_timer(event, npc, 0) {
        ctx.add_timer(event, delay, npc, 0);
    }
}

fn schedule_next_respawn(ctx: &mut QuestCtx) {
    let now = ctx.world.now_millis();
    let delay = next_respawn_at(now) - now;
    set_respawn(ctx.world, delay);
    start_quest_timer(ctx, "CLEAR_STATUS", ms(delay), 0);
}

/// `addSpawn(STAGES_NPCS[stage - 1][0], ANTHARAS_LOC, false, 0)` and
/// `addBoss`.
fn spawn_antharas(ctx: &mut QuestCtx) -> Option<i32> {
    let stage = stage(ctx.world).clamp(1, 3);
    let oid = ctx.add_spawn(
        STAGES_NPCS[stage as usize - 1][0],
        ANTHARAS_LOC,
        false,
        0,
        0,
    );
    ctx.world.antharas.antharas = oid;
    if let Some(oid) = oid {
        grand_boss::add_boss(ctx.world, ANTHARAS_CLIENT_ID, oid);
    }
    oid
}

/// The tail every spawn path shares: minions now, the egg sync, and the
/// despawn at the end of the hour.
fn start_fight(ctx: &mut QuestCtx, boss: i32) {
    let stage = stage(ctx.world);
    set_previous_spawn_stage(ctx.world, stage);
    with_npc(ctx, boss, |c| on_antharas_event(c, "SPAWN_MINION"));
    start_quest_timer(ctx, "SYNCHRONIZE_EGG_POSITION", 300, boss);
    let end = millis_to_end(ctx.world.now_millis());
    start_quest_timer(ctx, "DESPAWN_ANTHARAS", ms(end), boss);
}

/// `notifyEvent(event, npc, null)`: run with another NPC in context.
fn with_npc<R>(ctx: &mut QuestCtx, npc: i32, f: impl FnOnce(&mut QuestCtx) -> R) -> R {
    let (saved_npc, saved_id, saved_player) = (ctx.npc, ctx.npc_id, ctx.player);
    ctx.npc = npc;
    ctx.npc_id = if npc == 0 {
        0
    } else {
        npc_id_of(ctx.world, npc)
    };
    let r = f(ctx);
    (ctx.npc, ctx.npc_id, ctx.player) = (saved_npc, saved_id, saved_player);
    r
}

/// The constructor's status branch, run once the grand-boss table is in.
fn init(ctx: &mut QuestCtx) {
    let now = ctx.world.now_millis();
    match status(ctx.world) {
        grand_boss::ALIVE => {
            if millis_to_end(now) <= 0 {
                set_status(ctx.world, grand_boss::DEAD);
                schedule_next_respawn(ctx);
            } else if let Some(boss) = spawn_antharas(ctx) {
                let stored = ctx
                    .world
                    .grand_bosses
                    .get(&ANTHARAS_CLIENT_ID)
                    .map(|b| (b.current_hp, b.current_mp));
                let restore = previous_spawn_stage(ctx.world) == stage(ctx.world);
                if let Some(v) = ctx
                    .world
                    .objects
                    .get_component_mut::<crate::model::components::stats::Vitals>(&boss)
                {
                    match stored {
                        Some((hp, mp)) if restore => {
                            v.cur_hp = hp.min(f64::from(v.max_hp));
                            v.cur_mp = mp.min(f64::from(v.max_mp));
                        }
                        _ => {
                            v.cur_hp = f64::from(v.max_hp);
                            v.cur_mp = f64::from(v.max_mp);
                        }
                    }
                }
                start_fight(ctx, boss);
            }
        }
        grand_boss::DEAD => {
            let respawn_time = ctx
                .world
                .grand_bosses
                .get(&ANTHARAS_CLIENT_ID)
                .map_or(0, |b| b.respawn_time);
            let remain = respawn_time - now;
            if remain > 0 {
                start_quest_timer(ctx, "CLEAR_STATUS", ms(remain), 0);
            } else if millis_to_end(now) <= 0 {
                set_status(ctx.world, grand_boss::DEAD);
                schedule_next_respawn(ctx);
            } else {
                set_status(ctx.world, grand_boss::ALIVE);
                if let Some(boss) = spawn_antharas(ctx) {
                    start_fight(ctx, boss);
                }
            }
        }
        _ => {}
    }
}

/// `calcEggPosition(eggNum)`: on a 1100-unit circle around Antharas, at
/// `45 * (eggNum + 1)` degrees, raised by twice the egg's height.
fn calc_egg_position(world: &World, egg_num: usize) -> Option<(i32, i32, i32)> {
    let boss = live_antharas(world)?;
    let (x, y, z) = crate::game_loop::space::position::pos_of(world, boss)?;
    let radians = ((45 * (egg_num + 1)) as f64).to_radians();
    let height = world
        .data
        .npc_data
        .get(ANTHARAS_EGG_ID)
        .map_or(0, |t| t.collision_height as i32);
    Some((
        (f64::from(x) + 1100.0 * radians.cos()) as i32,
        (f64::from(y) + 1100.0 * radians.sin()) as i32,
        z + height * 2,
    ))
}

/// `onEvent`'s first half: a null NPC or an Antharas.
fn on_antharas_event(ctx: &mut QuestCtx, event: &str) {
    let npc = ctx.npc;
    match event {
        "SET_REGEN" => {
            if npc != 0 {
                if let Some((cur, max)) = crate::game_loop::helpers::hp_pair(ctx.world, npc) {
                    let skill = if cur < max * 0.25 {
                        ANTH_REGEN_4
                    } else if cur < max * 0.5 {
                        ANTH_REGEN_3
                    } else if cur < max * 0.75 {
                        ANTH_REGEN_2
                    } else {
                        ANTH_REGEN_1
                    };
                    if !crate::game_loop::skills::abnormal::has_buff(ctx.world, npc, skill) {
                        ctx.npc_cast(npc, npc, skill, 1);
                    }
                }
                start_quest_timer(ctx, "SET_REGEN", 60_000, npc);
            }
        }
        "SPAWN_MINION" => {
            let Some(boss) = live_antharas(ctx.world) else {
                return;
            };
            crate::game_loop::helpers::update_admin_flags(ctx.world, boss, |f| f.invul = true);
            for i in 1..=ANTHARAS_EGG_COUNT {
                let slot = ctx.world.antharas.eggs[i - 1];
                if slot.is_none_or(|egg| is_dead(ctx.world, egg)) {
                    let loc = calc_egg_position(ctx.world, i)
                        .or_else(|| crate::game_loop::space::position::pos_of(ctx.world, boss));
                    let Some((x, y, z)) = loc else {
                        continue;
                    };
                    let end = millis_to_end(ctx.world.now_millis());
                    let egg = ctx.add_spawn(ANTHARAS_EGG_ID, (x, y, z, 0), false, ms(end), 0);
                    if let Some(egg) = egg {
                        ctx.world
                            .objects
                            .add_components(&egg, (CoreAiDisabled, Immobilized));
                    }
                    ctx.world.antharas.eggs[i - 1] = egg;
                }
            }
            start_quest_timer(ctx, "SPAWN_MINION", 900_000, npc);
        }
        "SYNCHRONIZE_EGG_POSITION" => {
            for i in 1..=ANTHARAS_EGG_COUNT {
                let Some(egg) = ctx.world.antharas.eggs[i - 1] else {
                    continue;
                };
                if is_dead(ctx.world, egg) {
                    continue;
                }
                let Some((nx, ny, nz)) = calc_egg_position(ctx.world, i) else {
                    continue;
                };
                let Some((ex, ey, ez)) = crate::game_loop::space::position::pos_of(ctx.world, egg)
                else {
                    continue;
                };
                let moving = ctx
                    .world
                    .objects
                    .has_component::<crate::model::components::space::Movement>(&egg);
                let dist = crate::geo::distance::dist3d_xyz(ex, ey, ez, nx, ny, nz);
                if dist > 100.0 && !moving {
                    let target = ctx.world.geo.get_valid_location(ex, ey, ez, nx, ny, nz);
                    let boss = ctx.world.antharas.antharas.unwrap_or(0);
                    if ctx.can_see(egg, boss) {
                        // `setIntentionMoveTo`, refused by `setImmobilized`.
                        if !ctx.is_movement_disabled(egg) {
                            ctx.npc_move_to(egg, target);
                        }
                    } else if let Some((bx, by, bz)) =
                        crate::game_loop::space::position::pos_of(ctx.world, boss)
                    {
                        ctx.npc_teleport(egg, (bx, by, bz));
                    }
                }
            }
            let boss = ctx.world.antharas.antharas.unwrap_or(0);
            start_quest_timer(ctx, "SYNCHRONIZE_EGG_POSITION", 300, boss);
        }
        "CLEAR_STATUS" => {
            let boss = spawn_antharas(ctx);
            ctx.world.broadcast_to_all_online(&sp::earthquake(
                ANTHARAS_LOC.0,
                ANTHARAS_LOC.1,
                ANTHARAS_LOC.2,
                20,
                10,
            ));
            set_status(ctx.world, grand_boss::ALIVE);
            if let Some(boss) = boss {
                start_fight(ctx, boss);
            }
        }
        "DESPAWN_ANTHARAS" => {
            let Some(boss) = live_antharas(ctx.world) else {
                return;
            };
            with_npc(ctx, 0, |c| {
                c.player = 0;
                on_antharas_event(c, "DESPAWN_MINIONS");
            });
            ctx.cancel_timer("CLEAR_STATUS", 0, 0);
            for t in [
                "SET_REGEN",
                "SPAWN_MINION",
                "SYNCHRONIZE_EGG_POSITION",
                "DESPAWN_ANTHARAS",
            ] {
                ctx.cancel_timer(t, npc, 0);
            }
            set_stage(ctx.world, 1);
            ctx.delete_npc_of(boss);
            ctx.world.antharas.antharas = None;
            set_status(ctx.world, grand_boss::DEAD);
            tracing::info!("Antharas Despawned, because not killed in time.");
            schedule_next_respawn(ctx);
        }
        "RESPAWN_ANTHARAS" => {
            let player = ctx.player;
            if status(ctx.world) == grand_boss::DEAD {
                set_respawn(ctx.world, 0);
                ctx.cancel_timer("CLEAR_STATUS", 0, 0);
                with_npc(ctx, 0, |c| on_antharas_event(c, "CLEAR_STATUS"));
                admin_message(ctx, player, "Antharas: Antharas has been respawned.");
            } else {
                admin_message(
                    ctx,
                    player,
                    "Antharas: You cannot respawn Antharas while he is alive!",
                );
            }
        }
        "DESPAWN_MINIONS" => {
            let player = ctx.player;
            if status(ctx.world) == grand_boss::ALIVE {
                for oid in creatures_in_zone(ctx.world) {
                    if is_antharas_minion_id(npc_id_of(ctx.world, oid)) {
                        ctx.delete_npc_of(oid);
                    }
                }
                admin_message(ctx, player, "Antharas: All minions have been deleted!");
            } else {
                admin_message(
                    ctx,
                    player,
                    "Antharas: You can't despawn minions right now!",
                );
            }
        }
        "ABORT_FIGHT" => {
            let player = ctx.player;
            if status(ctx.world) == grand_boss::ALIVE {
                set_status(ctx.world, grand_boss::ALIVE);
                let boss = ctx.world.antharas.antharas.unwrap_or(0);
                ctx.cancel_timer("SPAWN_MINION", boss, 0);
                for oid in creatures_in_zone(ctx.world) {
                    let is_player = ctx
                        .world
                        .objects
                        .has_component::<crate::model::Player>(&oid);
                    if !is_player {
                        if is_antharas_id(npc_id_of(ctx.world, oid)) {
                            let (x, y, z, _) = ANTHARAS_LOC;
                            ctx.npc_teleport(oid, (x, y, z));
                        } else {
                            ctx.delete_npc_of(oid);
                        }
                    } else if !crate::game_loop::helpers::is_gm(ctx.world, oid) {
                        let x = 79800 + ctx.world.roll(600);
                        let y = 151200 + ctx.world.roll(1100);
                        crate::game_loop::combat::death::teleport_player(
                            ctx.world, oid, x, y, -3534,
                        );
                    }
                }
                admin_message(ctx, player, "Antharas: Fight has been aborted!");
            } else {
                admin_message(ctx, player, "Antharas: You can't abort fight right now!");
            }
        }
        "MANAGE_SKILL" => manage_skills(ctx, npc),
        _ => {}
    }
}

/// `player.sendMessage(...)`; Java guards the minion events on a non-null
/// player and would throw on the other two, so all skip a null one.
fn admin_message(ctx: &mut QuestCtx, player: i32, text: &str) {
    if player != 0
        && let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player)
    {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

/// `ZONE.getCharactersInside()`: the players and NPCs inside zone 70050.
fn creatures_in_zone(world: &World) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(ZONE) else {
        return Vec::new();
    };
    let mut out: Vec<i32> = world
        .npcs_by_id
        .values()
        .flatten()
        .copied()
        .filter(|&oid| crate::game_loop::helpers::in_zone(world, oid, zone))
        .collect();
    out.extend(crate::game_loop::space::zones::players_in_zone(world, ZONE));
    out
}

/// `teleToLocation(x, y, z, heading, true)`: scattered by
/// `MaxOffsetOnTeleport` on both axes.
fn teleport_scattered(world: &mut World, player: i32, (x, y, z): (i32, i32, i32)) {
    let offset = world.cfg.character.max_offset_on_teleport.max(0);
    let (x, y) = if offset > 0 {
        let span = offset * 2 + 1;
        (x - offset + world.roll(span), y - offset + world.roll(span))
    } else {
        (x, y)
    };
    crate::game_loop::combat::death::teleport_player(world, player, x, y, z);
}

/// `onEvent`'s Herphah half.
fn on_herphah_event(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let teleport = |ctx: &mut QuestCtx, loc| teleport_scattered(ctx.world, ctx.player, loc);
    match event {
        "TELEPORT_INSIDE_LIST" => {
            return Some(if ctx.player_level() < 85 {
                format!("{HERPHAH}-WEAK.html")
            } else if live_antharas(ctx.world).is_none() {
                format!("{HERPHAH}-NO_ANTHARAS.html")
            } else {
                format!("{HERPHAH}-TELEPORTS.html")
            });
        }
        "TELEPORT_GIRAN" => {
            if dist2d(ctx.world, ctx.npc, ctx.player).is_some_and(|d| d < 500.0) {
                teleport(ctx, GIRAN_LOC);
            }
        }
        "TELEPORT_12" => teleport(ctx, (125912, 121272, -3957)),
        "TELEPORT_2" => teleport(ctx, (128392, 122680, -3957)),
        "TELEPORT_5" => teleport(ctx, (127016, 125560, -3957)),
        "TELEPORT_7" => teleport(ctx, (124312, 125656, -3956)),
        "TELEPORT_10" => teleport(ctx, (123416, 122440, -3956)),
        "34241.html" => return Some(event.to_string()),
        _ => {}
    }
    None
}

fn dist2d(world: &World, a: i32, b: i32) -> Option<f64> {
    let (ax, ay, _) = crate::game_loop::space::position::pos_of(world, a)?;
    let (bx, by, _) = crate::game_loop::space::position::pos_of(world, b)?;
    Some((f64::from(ax - bx)).hypot(f64::from(ay - by)))
}

fn handle_event(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    if ctx.npc == 0 || is_antharas_id(ctx.npc_id) {
        on_antharas_event(ctx, event);
        None
    } else if ctx.npc_id == HERPHAH {
        on_herphah_event(ctx, event)
    } else {
        None
    }
}

/// `refreshAiParams` over the script-wide table.
fn refresh_ai_params(world: &mut World, attacker: i32, damage: i32) {
    let new_val = damage + world.roll(3000);
    let slots = &mut world.antharas.attackers;
    if let Some(slot) = slots.iter_mut().find(|s| s.0 != 0 && s.0 == attacker) {
        if slot.1 < damage + 1000 {
            slot.1 = new_val;
        }
        return;
    }
    let min = slots.iter().map(|s| s.1).min().unwrap_or(0);
    if let Some(slot) = slots.iter_mut().find(|s| s.1 == min) {
        *slot = (attacker, new_val);
    }
}

/// `Util.calculateAngleFrom` — the angle from `a` to `b` in degrees, `0..360`.
///
/// Java's `npc.calculateDirectionTo(c2)` is this world angle; Antharas'
/// heading never enters it, so the "behind him" windows below really mean
/// "due west of him".
fn angle_between(ax: i32, ay: i32, bx: i32, by: i32) -> f64 {
    let deg = f64::from(by - ay).atan2(f64::from(bx - ax)).to_degrees();
    if deg < 0.0 { deg + 360.0 } else { deg }
}

fn tail_arc(dist: f64, dir: f64) -> bool {
    (dist < 1423.0 && dir < 188.0 && dir > 172.0) || (dist < 802.0 && dir < 194.0 && dir > 166.0)
}

fn debuff_arc(dist: f64, dir: f64) -> bool {
    (dist < 850.0 && dir < 210.0 && dir > 150.0) || (dist < 425.0 && dir < 270.0 && dir > 90.0)
}

/// `manageSkills`' ladder: `(skill, level, cast on the target)`. A chain of
/// `else if`, so each listed chance only applies once every roll above it has
/// failed.
pub(crate) fn choose_skill(world: &mut World, ratio: f64, dist: f64, dir: f64) -> (i32, i32, bool) {
    let on_target = |id| (id, 1, true);
    let on_self = |id| (id, 1, false);
    let fear = |w: &mut World| {
        if w.roll(2) == 0 {
            on_target(ANTH_FEAR)
        } else {
            on_target(ANTH_FEAR_SHORT)
        }
    };
    if ratio < 0.25 {
        if world.roll(100) < 30 {
            (ANTH_MOUTH.0, ANTH_MOUTH.1, true)
        } else if world.roll(100) < 80 && tail_arc(dist, dir) {
            on_self(ANTH_TAIL)
        } else if world.roll(100) < 40 && debuff_arc(dist, dir) {
            on_self(ANTH_DEBUFF)
        } else if world.roll(100) < 10 && dist < 1100.0 {
            on_self(ANTH_JUMP)
        } else if world.roll(100) < 10 {
            on_target(ANTH_METEOR)
        } else if world.roll(100) < 6 {
            on_target(ANTH_BREATH)
        } else if world.roll(2) == 0 {
            on_target(ANTH_NORM_ATTACK_EX)
        } else if world.roll(100) < 5 {
            fear(world)
        } else {
            on_target(ANTH_NORM_ATTACK)
        }
    } else if ratio < 0.5 {
        if world.roll(100) < 80 && tail_arc(dist, dir) {
            on_self(ANTH_TAIL)
        } else if world.roll(100) < 40 && debuff_arc(dist, dir) {
            on_self(ANTH_DEBUFF)
        } else if world.roll(100) < 10 && dist < 1100.0 {
            on_self(ANTH_JUMP)
        } else if world.roll(100) < 7 {
            on_target(ANTH_METEOR)
        } else if world.roll(100) < 6 {
            on_target(ANTH_BREATH)
        } else if world.roll(2) == 0 {
            on_target(ANTH_NORM_ATTACK_EX)
        } else if world.roll(100) < 5 {
            fear(world)
        } else {
            on_target(ANTH_NORM_ATTACK)
        }
    } else if ratio < 0.75 {
        if world.roll(100) < 80 && tail_arc(dist, dir) {
            on_self(ANTH_TAIL)
        } else if world.roll(100) < 10 && dist < 1100.0 {
            on_self(ANTH_JUMP)
        } else if world.roll(100) < 5 {
            on_target(ANTH_METEOR)
        } else if world.roll(100) < 6 {
            on_target(ANTH_BREATH)
        } else if world.roll(2) == 0 {
            on_target(ANTH_NORM_ATTACK_EX)
        } else if world.roll(100) < 5 {
            fear(world)
        } else {
            on_target(ANTH_NORM_ATTACK)
        }
    } else if world.roll(100) < 80 && tail_arc(dist, dir) {
        on_self(ANTH_TAIL)
    } else if world.roll(100) < 3 {
        on_target(ANTH_METEOR)
    } else if world.roll(100) < 6 {
        on_target(ANTH_BREATH)
    } else if world.roll(2) == 0 {
        on_target(ANTH_NORM_ATTACK_EX)
    } else if world.roll(100) < 5 {
        fear(world)
    } else {
        on_target(ANTH_NORM_ATTACK)
    }
}

/// `manageSkills`.
fn manage_skills(ctx: &mut QuestCtx, npc: i32) {
    if npc == 0
        || ctx.is_casting_now(npc)
        || ctx.world.objects.has_component::<CoreAiDisabled>(&npc)
        || !crate::game_loop::combat::has_attack_stance(ctx.world, npc)
    {
        return;
    }
    let Some((nx, ny, nz)) = crate::game_loop::space::position::pos_of(ctx.world, npc) else {
        return;
    };
    for i in 0..3 {
        let oid = ctx.world.antharas.attackers[i].0;
        let gone = oid == 0
            || is_dead(ctx.world, oid)
            || crate::game_loop::space::position::pos_of(ctx.world, oid).is_none_or(|(x, y, z)| {
                crate::geo::distance::dist3d_xyz(nx, ny, nz, x, y, z) > 9000.0
            });
        if gone {
            ctx.world.antharas.attackers[i].1 = 0;
        }
    }
    let a = ctx.world.antharas.attackers;
    let mut pick: Option<usize> = None;
    let mut i2 = 0;
    if a[0].1 > a[1].1 {
        (pick, i2) = (Some(0), a[0].1);
    } else if a[1].1 > 0 {
        (pick, i2) = (Some(1), a[1].1);
    }
    if a[2].1 > i2 {
        (pick, i2) = (Some(2), a[2].1);
    }
    let Some(idx) = pick.filter(|_| i2 > 0) else {
        return;
    };
    if ctx.world.roll(100) < 70 {
        ctx.world.antharas.attackers[idx].1 = 500;
    }
    let c2 = a[idx].0;
    let Some((tx, ty, tz)) = crate::game_loop::space::position::pos_of(ctx.world, c2) else {
        return;
    };
    let dist = crate::geo::distance::dist3d_xyz(nx, ny, nz, tx, ty, tz);
    let dir = angle_between(nx, ny, tx, ty);
    let ratio = crate::game_loop::helpers::hp_pair(ctx.world, npc)
        .map_or(1.0, |(cur, max)| if max > 0.0 { cur / max } else { 1.0 });
    let (skill, level, on_target) = choose_skill(ctx.world, ratio, dist, dir);
    let target = if on_target { c2 } else { npc };
    ctx.npc_cast(npc, target, skill, level);
}

/// `ai/bosses/Antharas/Antharas`.
pub struct Antharas;

const KILL_IDS: [i32; 4] = [29151, 29152, 29153, ANTHARAS_EGG_ID];
const SPAWN_IDS: [i32; 7] = [29151, 29148, 29152, 29149, 29153, 29150, HERPHAH];
const BOSS_IDS: [i32; 3] = [29151, 29152, 29153];

impl QuestScript for Antharas {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Antharas"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Antharas"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_IDS
    }
    fn attack_npcs(&self) -> &[i32] {
        &BOSS_IDS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SPAWN_IDS
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &BOSS_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        init(ctx);
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        handle_event(ctx, event)
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        handle_event(ctx, event);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (x, y, _) = crate::game_loop::space::position::pos_of(ctx.world, ctx.npc)?;
        let off = f64::from(x - OUTSIDE_HERPHAH_LOC.0).hypot(f64::from(y - OUTSIDE_HERPHAH_LOC.1));
        if off > 200.0 {
            let player = ctx.player;
            let state = &mut ctx.world.antharas;
            if state.unclaimed.contains(&player) && {
                let n = state.claimed;
                state.claimed += 1;
                n < REWARD_LIMIT
            } {
                state.unclaimed.remove(&player);
                let count = match state.rewards_stage {
                    1 => 1,
                    2 => 5,
                    _ => 10,
                };
                crate::game_loop::character::inventory::give_item_with_earned_message(
                    ctx.world,
                    ctx.client_id,
                    player,
                    REWARD_ITEM,
                    count,
                );
            }
            return None;
        }
        Some(format!("{HERPHAH}.html"))
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let player = ctx.player;
        if !is_antharas_id(ctx.npc_id) || player == 0 {
            return;
        }
        crate::game_loop::npc::bosses::combat::anti_strider(ctx.world, npc, player);
        let damage = ctx.world.quest_attack_damage;
        let melee = ctx.attack_skill_id().is_none();
        if let Some(weighted) = boss_threat::weighted_damage(ctx.world, npc, damage, melee) {
            refresh_ai_params(ctx.world, player, weighted);
        }
        manage_skills(ctx, npc);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if killer == 0 {
            return;
        }
        let npc = ctx.npc;
        if is_antharas_id(ctx.npc_id) {
            let current_stage = stage(ctx.world);
            ctx.world.antharas.antharas = None;
            with_npc(ctx, 0, |c| {
                c.player = 0;
                on_antharas_event(c, "DESPAWN_MINIONS");
            });
            ctx.world
                .broadcast_to_all_online(&sp::ex_show_screen_message_npc_string_effect(
                    DEFEATED_MSG,
                    2,
                    15000,
                    true,
                    &[],
                ));
            crate::game_loop::space::zones::broadcast_to_zone(
                ctx.world,
                ZONE,
                &sp::play_sound("BS01_D"),
            );
            schedule_next_respawn(ctx);
            for t in [
                "SET_REGEN",
                "SPAWN_MINION",
                "SYNCHRONIZE_EGG_POSITION",
                "DESPAWN_ANTHARAS",
            ] {
                ctx.cancel_timer(t, npc, 0);
            }
            set_status(ctx.world, grand_boss::DEAD);
            if let Some(loc) = ctx.npc_location(npc) {
                ctx.add_spawn(HERPHAH, loc, false, HERPHAH_DESPAWN_MS, 0);
            }
            let members = if let Some((_, members)) = ctx.command_channel() {
                members
            } else if let Some(members) = ctx.party_members() {
                members
            } else {
                vec![killer]
            };
            let state = &mut ctx.world.antharas;
            state.unclaimed.clear();
            state.claimed = 0;
            state.rewards_stage = current_stage;
            state.unclaimed.extend(members);
            set_stage(ctx.world, current_stage + 1);
        } else if ctx.npc_id == ANTHARAS_EGG_ID {
            if let Some(boss) = live_antharas(ctx.world) {
                let stage = stage(ctx.world).clamp(1, 3);
                let loc = ctx.npc_location(boss);
                let end = millis_to_end(ctx.world.now_millis());
                if let Some(loc) = loc
                    && let Some(dragon) =
                        ctx.add_spawn(STAGES_NPCS[stage as usize - 1][1], loc, false, ms(end), 0)
                {
                    ctx.npc_add_damage_hate(dragon, killer, 0.0, 999.0);
                    ctx.seed_npc_attack(dragon, killer);
                }
            }
            let eggs = ctx.world.antharas.eggs;
            let eggs_alive = eggs.iter().flatten().any(|&egg| !is_dead(ctx.world, egg));
            if !eggs_alive && let Some(boss) = live_antharas(ctx.world) {
                crate::game_loop::helpers::update_admin_flags(ctx.world, boss, |f| {
                    f.invul = false;
                });
            }
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        use crate::game_loop::npc::spawn_scripts::SpawnActivity;
        let npc = ctx.npc;
        let random_animation =
            crate::game_loop::npc::npc_template(ctx.world, npc).is_none_or(|t| t.random_animation);
        let random_walk =
            crate::game_loop::npc::npc_template(ctx.world, npc).is_some_and(|t| t.random_walk);
        if is_antharas_id(ctx.npc_id) {
            ctx.world.objects.add_components(
                &npc,
                (
                    NoReturnToSpawn,
                    SpawnActivity {
                        random_walk: false,
                        random_animation,
                    },
                ),
            );
            ctx.cancel_timer("SET_REGEN", npc, 0);
            start_quest_timer(ctx, "SET_REGEN", 60_000, npc);
        } else if is_antharas_minion_id(ctx.npc_id) {
            ctx.world.objects.add_components(
                &npc,
                (
                    NoReturnToSpawn,
                    SpawnActivity {
                        random_walk: false,
                        random_animation,
                    },
                ),
            );
        } else if ctx.npc_id == HERPHAH {
            ctx.world.objects.add_components(
                &npc,
                SpawnActivity {
                    random_walk,
                    random_animation: false,
                },
            );
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let npc = ctx.npc;
        start_quest_timer(ctx, "MANAGE_SKILL", 1000, npc);
    }
}

/// `ai/bosses/Antharas/AntharasEntrance`.
pub struct AntharasEntrance;

impl QuestScript for AntharasEntrance {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AntharasEntrance"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Antharas"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &[ENTRANCE_ZONE]
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&creature)
        {
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                creature,
                crate::network::enter_world::event_trigger(ENTRANCE_EMITTER_ID, true),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-01 was a Sunday.
    const SUN: i64 = 1_793_491_200_000;

    #[test]
    fn the_fight_ends_at_21_00_every_day() {
        assert_eq!(millis_to_end(SUN + 20 * HOUR_MS), HOUR_MS);
        assert_eq!(millis_to_end(SUN + 21 * HOUR_MS), 0);
        // Monday morning: the day check is commented out in Java.
        assert_eq!(millis_to_end(SUN + DAY_MS + 9 * HOUR_MS), 12 * HOUR_MS);
    }

    #[test]
    fn respawn_waits_for_the_next_sunday_20_00() {
        assert_eq!(next_respawn_at(SUN + 19 * HOUR_MS), SUN + 20 * HOUR_MS);
        assert_eq!(
            next_respawn_at(SUN + 20 * HOUR_MS),
            SUN + 7 * DAY_MS + 20 * HOUR_MS
        );
        assert_eq!(
            next_respawn_at(SUN + 3 * DAY_MS),
            SUN + 7 * DAY_MS + 20 * HOUR_MS
        );
    }
}
