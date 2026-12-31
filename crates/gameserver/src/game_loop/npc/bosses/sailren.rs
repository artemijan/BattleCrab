//! The kill chain counts living mobs tagged [`SailrenWaveMob`], since the same
//! mobs also spawn in the open world. [`SailrenWaveMob`]: `SailrenWaveMob`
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
const CUBIC: i32 = 32107;
pub(crate) const STATUE: i32 = 32109;
const GAZKH: i32 = 8784;

pub(crate) const SCRIPT: &str = "Sailren";
const GATHER_RANGE: f64 = 1000.0;

const MOVIE_NPC: i32 = 32110;
const MOVIE_LIFETIME_MS: u64 = 26_000;
pub(crate) const ANIMATION: &str = "ANIMATION";
pub(crate) const ANIMATION_MS: u64 = 2_000;
pub(crate) const CINEMATIC_SKILL: (i32, i32) = (5090, 1);
pub(crate) const CAMERA: &str = "CAMERA_";
const FIRST_CAMERA_MS: u64 = 4_100;
/// Each shot is force, two angles, time, range, duration, yaw, pitch, wide,
/// angle, unknown, then the delay in ms to the next.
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

const ENTER_LOC: (i32, i32, i32) = (27549, -6638, -2008);
const FIRST_WAVE_MS: u64 = 60_000;

const NEST: (i32, i32, i32) = (27313, -6766, -1975);
const SAILREN_POS: (i32, i32, i32) = (27549, -6638, -2008);
const CUBIC_POS: (i32, i32, i32) = (27644, -6638, -2008);

const ZONE: i32 = 70049;
pub(crate) const RESPAWN_VAR: &str = "SailrenRespawn";
const RESPAWN_DELAY_MS: i64 = 3_600_000;
const MAX_FIGHT_MS: u64 = 3_200_000;
const CHECK_ATTACK_MS: u64 = 120_000;
const INACTIVITY_LIMIT_MS: u64 = 600_000;
const CUBE_LIFETIME_MS: u64 = 300_000;

/// `seq` stands in for timer cancelling: a `TIME_OUT` or `CHECK_ATTACK` armed
/// under an older number is stale.
#[derive(Debug, Clone, Copy, Default)]
pub struct SailrenFight {
    pub in_fight: bool,
    pub last_attack_tick: u64,
    pub seq: u32,
}

const SAILREN_DELAY_MS: u64 = 180_000;
const ATTACK_ENABLE_MS: u64 = 24_600;
const ENGAGE_HATE: f64 = 999.0;

fn is_dead(world: &World) -> bool {
    crate::game_loop::upkeep::global_vars::get_i64(world, RESPAWN_VAR, 0)
        > commons::util::now_millis()
}

pub(crate) fn entry_refusal(world: &mut World, leader_oid: i32) -> Option<&'static str> {
    let Some((leader, _)) = crate::game_loop::party::leader_and_members(world, leader_oid) else {
        return Some("32109-01.html");
    };
    if is_dead(world) {
        return Some("32109-04.html");
    }
    if world.sailren.in_fight {
        return Some("32109-05.html");
    }
    if leader != leader_oid {
        return Some("32109-03.html");
    }
    if inventory::count_of(world, leader_oid, GAZKH) == 0 {
        return Some("32109-02.html");
    }
    None
}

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

pub(crate) fn on_wave_mob_attacked(world: &mut World, attacker_oid: i32) {
    if super::common::in_boss_zone(world, ZONE, attacker_oid) {
        world.sailren.last_attack_tick = world.tick;
    }
}

pub(crate) fn handle_check_attack(world: &mut World, seq: u32) {
    if seq != world.sailren.seq || !world.sailren.in_fight {
        return;
    }
    // A zone missing from the table (test worlds) counts as occupied.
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

pub(crate) fn handle_time_out(world: &mut World, seq: u32) {
    if seq == world.sailren.seq {
        time_out(world);
    }
}

fn time_out(world: &mut World) {
    world.sailren.in_fight = false;
    for player in super::common::players_in_lair_oids(world, ZONE) {
        crate::game_loop::death::teleport_to_town(world, player, 0);
    }
    for npc in super::common::npcs_in_zone(world, ZONE) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc);
    }
}

pub(crate) fn begin_fight(world: &mut World) {
    if !world.sailren.in_fight {
        return;
    }
    for _ in 0..3 {
        let dx = world.roll(150);
        let dy = world.roll(150);
        spawn_wave_mob(world, VELOCIRAPTOR, NEST.0 + dx, NEST.1 + dy, NEST.2);
    }
}

/// Every kill counts, even from outside the zone, or the ladder stalls for
/// good.
pub(crate) fn on_wave_kill(world: &mut World, killer_oid: i32, npc_id: i32) {
    match npc_id {
        VELOCIRAPTOR => {
            if count_alive(world, VELOCIRAPTOR) == 0 {
                let ptero = spawn_wave_mob(world, PTEROSAUR, NEST.0, NEST.1, NEST.2);
                engage(world, ptero, killer_oid);
            }
        }
        PTEROSAUR => {
            let trex = spawn_wave_mob(world, TREX, NEST.0, NEST.1, NEST.2);
            engage(world, trex, killer_oid);
        }
        TREX => {
            world.scheduler.schedule(
                world.tick + data::model::ticks::ms_to_ticks(SAILREN_DELAY_MS),
                ScheduledTask::SailrenSpawn,
            );
        }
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
        // He stays rooted and `ATTACK` is still armed, so he cannot stay rooted
        // forever.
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

/// Returns the delay to the next shot, `None` after the last.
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

pub(crate) fn handle_attack_enable(world: &mut World, sailren_oid: i32) {
    if let Some(f) = world.objects.get_component_mut::<AdminFlags>(&sailren_oid) {
        f.invul = false;
    }
    world.objects.remove_component::<Immobilized>(&sailren_oid);
}

fn spawn_wave_mob(world: &mut World, npc_id: i32, x: i32, y: i32, z: i32) -> i32 {
    let oid = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, 0).unwrap_or(0);
    if oid != 0 {
        world.objects.add_components(&oid, SailrenWaveMob);
    }
    oid
}

fn engage(world: &mut World, mob: i32, killer_oid: i32) {
    if mob != 0 {
        crate::game_loop::npc::minions::add_hate(world, mob, killer_oid, ENGAGE_HATE);
    }
}

/// The just-killed mob is already flagged dead, so it is not counted.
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
