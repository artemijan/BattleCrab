//! Sailren (`ai/bosses/Sailren`) — the wave-summon raid.
//!
//! Sailren isn't a standing boss: a party leader offers a **Gazkh** at Shilen's
//! Stone Statue, and the fight climbs a ladder of dinosaurs — three
//! Velociraptors, then a Pterosaur, then a Tyrannosaurus, then Sailren himself.
//! Each rung spawns the next on death.
//!
//! The kill-chain counts the living tagged mobs rather than a kill counter.
//! The wave mobs also spawn in the open world, so a [`SailrenWaveMob`] marker
//! scopes the chain to this fight. Java's `_raidStatus` is [`SailrenFight`]
//! (`IN_FIGHT` from the entry to the end) and the global variable
//! `SailrenRespawn` (DEAD for an hour after the kill, kept over a restart). A
//! fight that runs 3 200 s, or sees no blow for 10 minutes, ends with
//! `TIME_OUT`: the players go to town and every NPC in the zone is removed;
//! the same happens five minutes after Sailren falls.
//!
//! [`SailrenWaveMob`]: SailrenWaveMob
use crate::game_loop::character::inventory;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::combat::Immobilized;
use data::model::components::player::AdminFlags;
use data::model::components::stats::Vitals;
use data::model::components::summons::SailrenWaveMob;

const SAILREN: i32 = 29065;
const VELOCIRAPTOR: i32 = 22218;
const PTEROSAUR: i32 = 22199;
const TREX: i32 = 22217;
/// Teleportation Cubic — the exit spawned when Sailren falls.
const CUBIC: i32 = 32107;
/// Shilen's Stone Statue — the entry NPC.
pub(crate) const STATUE: i32 = 32109;
/// Gazkh — the party leader's entry ticket.
const GAZKH: i32 = 8784;

/// The script's name (`Quest Sailren <event>` in the htmls), which its
/// timers run under.
pub(crate) const SCRIPT: &str = "Sailren";
/// `TELEPORT_STATUE_RADIUS`: who stands this near the statue (3D) goes in.
const GATHER_RANGE: f64 = 1000.0;

/// The invisible camera pivot of the intro (`MOVIE_NPC_ID`), spawned 30 above
/// Sailren for `MOVIE_NPC_LIFETIME_MILLIS`.
const MOVIE_NPC: i32 = 32110;
const MOVIE_LIFETIME_MS: u64 = 26_000;
/// `ANIMATION`: every 2 s the pivot casts 5090 on itself.
pub(crate) const ANIMATION: &str = "ANIMATION";
pub(crate) const ANIMATION_MS: u64 = 2_000;
pub(crate) const CINEMATIC_SKILL: (i32, i32) = (5090, 1);
/// `CAMERA_1` .. `CAMERA_6`, with the step's number behind it.
pub(crate) const CAMERA: &str = "CAMERA_";
/// `CAMERA_STEP_ONE_DELAY_MILLIS`.
const FIRST_CAMERA_MS: u64 = 4_100;
/// The intro's shots: the opening one, then `CAMERA_1` .. `CAMERA_6` — force,
/// the two angles, time, range, duration, yaw, pitch, wide, angle, unknown —
/// each with the milliseconds to the next (3 s, and 7 s from 5 to 6).
const INTRO_SHOTS: [([i32; 11], u64); 7] = [
    (
        [60, 110, 30, 4000, 1500, 20000, 0, 65, 1, 0, 0],
        FIRST_CAMERA_MS,
    ),
    ([100, 180, 30, 3000, 1500, 20000, 0, 50, 1, 0, 0], 3_000),
    ([150, 270, 25, 3000, 1500, 20000, 0, 30, 1, 0, 0], 3_000),
    ([160, 360, 20, 3000, 1500, 20000, 10, 15, 1, 0, 0], 3_000),
    ([160, 450, 10, 3000, 1500, 20000, 0, 10, 1, 0, 0], 3_000),
    ([160, 560, 0, 3000, 1500, 20000, 0, 10, 1, 0, 0], 7_000),
    ([70, 560, 0, 500, 1500, 7000, -15, 20, 1, 0, 0], 0),
];

/// Where the admitted party lands (Java `teleToLocation(27549, -6638, -2008)`).
const ENTER_LOC: (i32, i32, i32) = (27549, -6638, -2008);
/// Java delays the first wave 60 s after the party enters.
const FIRST_WAVE_MS: u64 = 60_000;

/// Where the dinosaurs enter (Java `addSpawn(..., 27313, -6766, -1975)`).
const NEST: (i32, i32, i32) = (27313, -6766, -1975);
/// Sailren's own entrance spot.
const SAILREN_POS: (i32, i32, i32) = (27549, -6638, -2008);
/// The exit cube's spot.
const CUBIC_POS: (i32, i32, i32) = (27644, -6638, -2008);

/// Sailren's zone (`SAILREN_ZONE_ID`).
const ZONE: i32 = 70049;
/// `GLOBAL_VAR_RESPAWN_TIME`: until when Sailren is dead.
pub(crate) const RESPAWN_VAR: &str = "SailrenRespawn";
/// `RESPAWN_DELAY_MILLIS`.
const RESPAWN_DELAY_MS: i64 = 3_600_000;
/// `MAX_FIGHT_DURATION_MILLIS`.
const MAX_FIGHT_MS: u64 = 3_200_000;
/// `INACTIVITY_CHECK_INTERVAL_MILLIS` and `INACTIVITY_LIMIT_MILLIS`.
const CHECK_ATTACK_MS: u64 = 120_000;
const INACTIVITY_LIMIT_MS: u64 = 600_000;
/// `TELEPORT_CUBE_LIFETIME_MILLIS`, also the delay of the post-kill `TIME_OUT`.
const CUBE_LIFETIME_MS: u64 = 300_000;

/// Java's in-memory `_raidStatus == IN_FIGHT` and `_lastAttackTime`. `seq`
/// stands in for `cancelQuestTimer`: a `TIME_OUT` or `CHECK_ATTACK` armed
/// under an older number is stale.
#[derive(Debug, Clone, Copy, Default)]
pub struct SailrenFight {
    pub in_fight: bool,
    pub last_attack_tick: u64,
    pub seq: u32,
}

/// Java `startQuestTimer("SPAWN_SAILREN", 180000)` after the Trex falls.
const SAILREN_DELAY_MS: u64 = 180_000;
/// Java `startQuestTimer("ATTACK", 24600, sailren)` — the intro's length.
const ATTACK_ENABLE_MS: u64 = 24_600;
/// The engage weight for `addAttackPlayerDesire`.
const ENGAGE_HATE: f64 = 999.0;

/// `_raidStatus == STATUS_DEAD`: the hour after the kill.
fn is_dead(world: &World) -> bool {
    crate::game_loop::upkeep::global_vars::get_i64(world, RESPAWN_VAR, 0)
        > commons::util::now_millis()
}

/// Java `onEvent("ENTER")`: the refusal html for a party that can't start (or
/// `None` when the leader may enter).
pub(crate) fn entry_refusal(world: &mut World, leader_oid: i32) -> Option<&'static str> {
    let Some((leader, _)) = crate::game_loop::party::leader_and_members(world, leader_oid) else {
        return Some("32109-01.html"); // not in a party
    };
    if is_dead(world) {
        return Some("32109-04.html"); // Sailren is resting
    }
    if world.sailren.in_fight {
        return Some("32109-05.html"); // a fight is already underway
    }
    if leader != leader_oid {
        return Some("32109-03.html"); // only the leader may enter
    }
    if inventory::count_of(world, leader_oid, GAZKH) == 0 {
        return Some("32109-02.html"); // no Gazkh
    }
    None
}

/// Admit the party members standing near the statue and arm the first wave
/// (Java teleports each member within 1000 of the statue, 3D, then
/// `SPAWN_VELOCIRAPTOR` 60 s out). The Gazkh is taken by the caller (it needs
/// the inventory-aware `QuestCtx`).
pub(crate) fn enter_party(world: &mut World, leader_oid: i32, statue_oid: i32) {
    let Some((_, members)) = crate::game_loop::party::leader_and_members(world, leader_oid) else {
        return;
    };
    let near: Vec<i32> = members
        .into_iter()
        .filter(|&m| {
            crate::game_loop::space::distance::within_3d(world, m, statue_oid, GATHER_RANGE)
        })
        .collect();
    for member in near {
        crate::game_loop::death::teleport_player(
            world,
            member,
            ENTER_LOC.0,
            ENTER_LOC.1,
            ENTER_LOC.2,
        );
    }
    // `_raidStatus = IN_FIGHT`, `_lastAttackTime = now`, and the fight's two
    // clocks.
    let seq = world.sailren.seq.wrapping_add(1);
    world.sailren = SailrenFight {
        in_fight: true,
        last_attack_tick: world.tick,
        seq,
    };
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(FIRST_WAVE_MS),
        ScheduledTask::SailrenBeginFight,
    );
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(MAX_FIGHT_MS),
        ScheduledTask::SailrenTimeOut { seq },
    );
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(CHECK_ATTACK_MS),
        ScheduledTask::SailrenCheckAttack { seq },
    );
}

/// `onAttack` on a wave mob or Sailren: a blow from inside the zone keeps the
/// fight alive.
pub(crate) fn on_wave_mob_attacked(world: &mut World, attacker_oid: i32) {
    if super::common::in_boss_zone(world, ZONE, attacker_oid) {
        world.sailren.last_attack_tick = world.tick;
    }
}

/// `CHECK_ATTACK`: ten minutes without a blow end the fight; an empty zone
/// stops the beat.
pub(crate) fn handle_check_attack(world: &mut World, seq: u32) {
    if seq != world.sailren.seq || !world.sailren.in_fight {
        return;
    }
    // An empty zone stops the beat (a zone missing from the table — test
    // worlds — counts as occupied, as the other boss gates fall open).
    if world.data.zone_data.by_id(ZONE).is_some()
        && super::common::players_in_lair_oids(world, ZONE).is_empty()
    {
        return;
    }
    if world.tick.saturating_sub(world.sailren.last_attack_tick)
        > data::model::ticks::ms_to_ticks(INACTIVITY_LIMIT_MS)
    {
        world.sailren.seq = seq.wrapping_add(1);
        time_out(world);
        return;
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(CHECK_ATTACK_MS),
        ScheduledTask::SailrenCheckAttack { seq },
    );
}

/// The `TIME_OUT` timer.
pub(crate) fn handle_time_out(world: &mut World, seq: u32) {
    if seq == world.sailren.seq {
        time_out(world);
    }
}

/// `handleTimeout`: `IN_FIGHT` falls back to ALIVE, the players in the zone go
/// to town and every NPC there is removed.
fn time_out(world: &mut World) {
    world.sailren.in_fight = false;
    for player in super::common::players_in_lair_oids(world, ZONE) {
        crate::game_loop::death::teleport_to_town(world, player, 0);
    }
    for npc in super::common::npcs_in_zone(world, ZONE) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc);
    }
}

/// Begin the encounter: the first three Velociraptors enter the nest.
pub(crate) fn begin_fight(world: &mut World) {
    if !world.sailren.in_fight {
        return; // the fight timed out first
    }
    for _ in 0..3 {
        let dx = world.roll(150);
        let dy = world.roll(150);
        spawn_wave_mob(world, VELOCIRAPTOR, NEST.0 + dx, NEST.1 + dy, NEST.2);
    }
}

/// Java `onKill` for a tagged wave mob — advance the ladder.
///
/// J, fixed: Java returns when the killer stands outside `SAILREN_ZONE`, so a
/// wave mob (or Sailren) shot from beyond the zone's edge stalls the ladder
/// for good. The mobs only exist inside the fight, so every kill counts here.
pub(crate) fn on_wave_kill(world: &mut World, killer_oid: i32, npc_id: i32) {
    match npc_id {
        // The last of the three Velociraptors summons the Pterosaur.
        VELOCIRAPTOR => {
            if count_alive(world, VELOCIRAPTOR) == 0 {
                let ptero = spawn_wave_mob(world, PTEROSAUR, NEST.0, NEST.1, NEST.2);
                engage(world, ptero, killer_oid);
            }
        }
        // The Pterosaur yields the Tyrannosaurus.
        PTEROSAUR => {
            let trex = spawn_wave_mob(world, TREX, NEST.0, NEST.1, NEST.2);
            engage(world, trex, killer_oid);
        }
        // The Tyrannosaurus falling arms Sailren's entrance, 3 minutes out.
        TREX => {
            world.scheduler.schedule(
                world.tick + data::model::ticks::ms_to_ticks(SAILREN_DELAY_MS),
                ScheduledTask::SailrenSpawn,
            );
        }
        // Sailren himself: DEAD for an hour, the exit cube for five minutes,
        // and the zone emptied when it goes.
        SAILREN => {
            world.sailren.in_fight = false;
            let respawn = commons::util::now_millis() + RESPAWN_DELAY_MS;
            crate::game_loop::upkeep::global_vars::set(world, RESPAWN_VAR, &respawn);
            if let Some(cube) = crate::game_loop::npc::spawn::spawn_npc_at(
                world,
                CUBIC,
                CUBIC_POS.0,
                CUBIC_POS.1,
                CUBIC_POS.2,
                0,
            ) {
                world.scheduler.schedule(
                    world.tick + data::model::ticks::ms_to_ticks(CUBE_LIFETIME_MS),
                    ScheduledTask::DespawnNpc { npc_oid: cube },
                );
            }
            let seq = world.sailren.seq.wrapping_add(1);
            world.sailren.seq = seq;
            world.scheduler.schedule(
                world.tick + data::model::ticks::ms_to_ticks(CUBE_LIFETIME_MS),
                ScheduledTask::SailrenTimeOut { seq },
            );
        }
        _ => {}
    }
}

/// `SPAWN_SAILREN`: Sailren enters invulnerable and rooted for the intro; the
/// `ATTACK` timer then lets him fight. The intro is seen from an invisible
/// pivot (32110) 30 above him: an opening shot, then `CAMERA_1` .. `CAMERA_6`,
/// while the pivot casts 5090 every 2 s until it goes after 26 s.
pub(crate) fn handle_spawn_sailren(world: &mut World) {
    let Some(sailren) = crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        SAILREN,
        SAILREN_POS.0,
        SAILREN_POS.1,
        SAILREN_POS.2,
        0,
    ) else {
        return;
    };
    world.objects.add_components(&sailren, SailrenWaveMob);
    world.objects.add_components(
        &sailren,
        (
            AdminFlags {
                invul: true,
                ..Default::default()
            },
            Immobilized,
        ),
    );
    let Some(movie) = crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        MOVIE_NPC,
        SAILREN_POS.0,
        SAILREN_POS.1,
        SAILREN_POS.2 + 30,
        0,
    ) else {
        // Java returns here, before `setInvul`; the port keeps him rooted
        // and arms `ATTACK` all the same, so he cannot stay rooted forever.
        arm_attack(world, sailren);
        return;
    };
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(MOVIE_LIFETIME_MS),
        ScheduledTask::DespawnNpc { npc_oid: movie },
    );
    let next = intro_shot(world, movie, 0);
    arm_attack(world, sailren);
    crate::game_loop::quests::timers::add(world, SCRIPT, ANIMATION, ANIMATION_MS, movie, 0, false);
    if let Some(delay) = next {
        crate::game_loop::quests::timers::add(
            world,
            SCRIPT,
            &format!("{CAMERA}1"),
            delay,
            movie,
            0,
            false,
        );
    }
}

fn arm_attack(world: &mut World, sailren: i32) {
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(ATTACK_ENABLE_MS),
        ScheduledTask::SailrenAttackEnable {
            sailren_oid: sailren,
        },
    );
}

/// Shot `step` of the intro (0 the opening one, 1-6 `CAMERA_n`) from the
/// pivot, to everyone in the zone; the delay to the next one, `None` after
/// the last.
pub(crate) fn intro_shot(world: &World, movie: i32, step: usize) -> Option<u64> {
    let (
        [
            force,
            a1,
            a2,
            time,
            range,
            duration,
            yaw,
            pitch,
            wide,
            angle,
            unk,
        ],
        next,
    ) = *INTRO_SHOTS.get(step)?;
    let pkt = network::server_packets::special_camera(
        movie, force, a1, a2, time, range, duration, yaw, pitch, wide, angle, unk,
    );
    crate::game_loop::space::zones::broadcast_to_zone(world, ZONE, &pkt);
    (step + 1 < INTRO_SHOTS.len()).then_some(next)
}

/// `ATTACK`: the intro is over — Sailren can be hurt and can move.
pub(crate) fn handle_attack_enable(world: &mut World, sailren_oid: i32) {
    if let Some(f) = world.objects.get_component_mut::<AdminFlags>(&sailren_oid) {
        f.invul = false;
    }
    world.objects.remove_component::<Immobilized>(&sailren_oid);
}

/// Spawn a wave mob and tag it into this fight.
fn spawn_wave_mob(world: &mut World, npc_id: i32, x: i32, y: i32, z: i32) -> i32 {
    let oid = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, 0).unwrap_or(0);
    if oid != 0 {
        world.objects.add_components(&oid, SailrenWaveMob);
    }
    oid
}

/// `addAttackPlayerDesire(mob, killer)` — the new arrival makes a beeline for
/// whoever felled the last one.
fn engage(world: &mut World, mob: i32, killer_oid: i32) {
    if mob != 0 {
        crate::game_loop::npc::minions::add_hate(world, mob, killer_oid, ENGAGE_HATE);
    }
}

/// Count the living tagged mobs of `npc_id` (the just-killed one is already
/// flagged dead, so it isn't counted).
fn count_alive(world: &mut World, npc_id: i32) -> usize {
    let mut n = 0;
    world
        .objects
        .for_each_mut::<(&data::model::npc::Npc, &Vitals, &SailrenWaveMob)>(|(mob, v, _)| {
            if mob.npc_id == npc_id && !v.dead {
                n += 1;
            }
        });
    n
}
