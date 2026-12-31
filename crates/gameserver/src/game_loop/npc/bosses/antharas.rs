use crate::game_loop::character::inventory;
use crate::game_loop::helpers::hp_pair;
use crate::game_loop::helpers::in_zone;
use crate::game_loop::npc::bosses::common::players_in_lair_oids;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::combat::CoreAiDisabled;

pub const ANTHARAS: i32 = 29068;
pub(crate) const BEHEMOTH: i32 = 29069;
const TERASQUE: i32 = 29190;

const REGEN_SKILLS: [i32; 4] = [4125, 4239, 4240, 4241];
const MINUTE_TICKS: u64 = 600;
const RESET_IDLE_TICKS: u64 = 9_000;
pub(crate) const ANTHARAS_HOME: (i32, i32, i32) = (185_708, 114_298, -8_221);
const INVALID_ATTACK_EXIT: (i32, i32, i32) = (80_464, 152_294, -3_534);

pub const DORMANT: i32 = 0;
pub const WAITING: i32 = 1;
pub const IN_FIGHT: i32 = 2;
pub const DEAD: i32 = 3;

const ENTRY_POINT: (i32, i32, i32) = (179_700, 113_800, -7709);
const FIGHT_POINT: (i32, i32, i32, i32) = (181_323, 114_850, -7623, 32542);
const EXIT_POINT: (i32, i32, i32) = (79800, 151_200, -3534);

const WAVE_INTERVAL_SECS: u64 = 300;
const MAX_MULTIPLIER: i32 = 4;
const GROWTH_ROLL_ABOVE: i32 = 10;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct AntharasMinions {
    pub count: i32,
    pub multiplier: i32,
}

/// The scheduler has no cancel, so each wave beat carries its chain's tick and
/// a beat from an older chain does nothing.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct AntharasWaveChain(pub u64);

pub(crate) fn handle_wave_beat(world: &mut World, antharas_oid: i32, armed: u64) {
    let current = world
        .objects
        .get_component::<AntharasWaveChain>(&antharas_oid)
        .map(|c| c.0);
    if current.is_none_or(|c| c == armed) {
        handle_wave(world, antharas_oid);
    }
}

pub(crate) fn begin_waves(world: &mut World, antharas_oid: i32) {
    if world
        .objects
        .get_component::<AntharasMinions>(&antharas_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&antharas_oid, AntharasMinions::default());
    }
    let armed = world.tick;
    world
        .objects
        .add_components(&antharas_oid, AntharasWaveChain(armed));
    world.scheduler.schedule(
        world.tick + WAVE_INTERVAL_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasMinionWave {
            antharas_oid,
            armed,
        },
    );
}

/// At 98 minions one dragon of a random type is still added, so the lair fills
/// to exactly 99.
pub(crate) fn handle_wave(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    let Some(state) = world
        .objects
        .get_component::<AntharasMinions>(&antharas_oid)
        .copied()
    else {
        return;
    };
    let mut spawned: Vec<i32> = Vec::new();

    if state.multiplier > 1 && state.count < 100 - (state.multiplier * 2) {
        for _ in 0..state.multiplier {
            spawned.push(BEHEMOTH);
            spawned.push(TERASQUE);
        }
    } else if state.count < 98 {
        spawned.push(BEHEMOTH);
        spawned.push(TERASQUE);
    } else if state.count < 99 {
        spawned.push(if world.roll(2) == 0 {
            BEHEMOTH
        } else {
            TERASQUE
        });
    }

    // The adds stand exactly on him with his heading, no random offset.
    let pos = maybe_position(world, antharas_oid);
    if let Some(p) = pos {
        for npc_id in &spawned {
            crate::game_loop::npc::spawn::spawn_npc_at(world, *npc_id, p.x, p.y, p.z, p.heading);
        }
    }

    let grow = world.roll(100) > GROWTH_ROLL_ABOVE;
    if let Some(s) = world
        .objects
        .get_component_mut::<AntharasMinions>(&antharas_oid)
    {
        s.count += spawned.len().to_i32();
        if grow && s.multiplier < MAX_MULTIPLIER {
            s.multiplier += 1;
        }
    }

    let armed = world
        .objects
        .get_component::<AntharasWaveChain>(&antharas_oid)
        .map_or(0, |c| c.0);
    world.scheduler.schedule(
        world.tick + WAVE_INTERVAL_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasMinionWave {
            antharas_oid,
            armed,
        },
    );
}

const SOCIAL_ROAR: i32 = 1;
const SOCIAL_SECOND: i32 = 2;

struct Beat {
    camera: [i32; 11],
    next_delay_ms: u64,
    social: Option<i32>,
}

/// Each beat schedules the next with a relative delay (unlike Valakas, which
/// arms all up front).
const BEATS: [Beat; 5] = [
    Beat {
        camera: [700, 13, -19, 0, 10000, 20000, 0, 0, 0, 0, 0],
        next_delay_ms: 3_000,
        social: None,
    },
    Beat {
        camera: [700, 13, 0, 6000, 10000, 20000, 0, 0, 0, 0, 0],
        next_delay_ms: 10_000,
        social: None,
    },
    Beat {
        camera: [3700, 0, -3, 0, 10000, 10000, 0, 0, 0, 0, 0],
        next_delay_ms: 200,
        social: Some(SOCIAL_ROAR),
    },
    Beat {
        camera: [1100, 0, -3, 22000, 10000, 30000, 0, 0, 0, 0, 0],
        next_delay_ms: 10_800,
        social: None,
    },
    Beat {
        camera: [1100, 0, -3, 300, 10000, 7000, 0, 0, 0, 0, 0],
        next_delay_ms: 1_900,
        social: None,
    },
];

const SECOND_SOCIAL_DELAY_MS: u64 = 5_200;

const MOVE_TO: (i32, i32, i32) = (179_011, 114_871, -7_704);

pub(crate) fn begin_cinematic(world: &mut World, antharas_oid: i32) {
    schedule_beat(world, antharas_oid, 0, 23);
}

fn schedule_beat(world: &mut World, antharas_oid: i32, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + (delay_ms * TICKS_PER_SECOND / 1000).max(1),
        ScheduledTask::AntharasCinematic { antharas_oid, step },
    );
}

pub(crate) fn handle_cinematic_step(world: &mut World, antharas_oid: i32, step: u8) {
    let Some(beat) = BEATS.get(step as usize) else {
        start_move(world, antharas_oid);
        return;
    };

    let pkt = network::server_packets::special_camera(
        antharas_oid,
        beat.camera[0],
        beat.camera[1],
        beat.camera[2],
        beat.camera[3],
        beat.camera[4],
        beat.camera[5],
        beat.camera[6],
        beat.camera[7],
        beat.camera[8],
        beat.camera[9],
        beat.camera[10],
    );
    broadcast_to_lair(world, &pkt);

    if let Some(action) = beat.social {
        let social = network::server_packets::social_action(antharas_oid, action);
        broadcast_to_lair(world, &social);
        world.scheduler.schedule(
            world.tick + SECOND_SOCIAL_DELAY_MS * TICKS_PER_SECOND / 1000,
            ScheduledTask::AntharasSocial { antharas_oid },
        );
    }

    schedule_beat(world, antharas_oid, step + 1, beat.next_delay_ms);
}

pub(crate) fn handle_social(world: &mut World, antharas_oid: i32) {
    let pkt = network::server_packets::social_action(antharas_oid, SOCIAL_SECOND);
    broadcast_to_lair(world, &pkt);
}

const HERO_RANGE: f64 = 4_000.0;

fn start_move(world: &mut World, antharas_oid: i32) {
    world
        .objects
        .remove_component::<CoreAiDisabled>(&antharas_oid);
    if world.cfg.grand_boss.antharas_recognize_hero
        && let Some(me) = maybe_position(world, antharas_oid)
    {
        let near: Vec<i32> = world
            .in_game_player_oids()
            .filter(|&p| maybe_position(world, p).is_some_and(|q| q.distance_3d(&me) <= HERO_RANGE))
            .collect();
        if let Some(pkt) = super::common::hero_greeting(world, &near) {
            broadcast_to_lair(world, &pkt);
        }
    }
    crate::game_loop::npc::ai::move_npc_to(world, antharas_oid, MOVE_TO.0, MOVE_TO.1, MOVE_TO.2);
    begin_waves(world, antharas_oid);
    world.objects.add_components(
        &antharas_oid,
        super::combat::BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasCheckAttack { antharas_oid },
    );
}

fn broadcast_to_lair(world: &World, pkt: &[u8]) {
    crate::game_loop::space::zones::broadcast_to_zone(world, LAIR_ZONE_ID, pkt);
}

const MAX_PEOPLE: usize = 200;
const GATHER_RANGE: f64 = 1000.0;
pub const PORTAL_STONE: i32 = 3865;
/// The "Antharas Nest" no-restart zone, used for broadcasts and occupancy.
const LAIR_ZONE_ID: i32 = 70050;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryVerdict {
    BossDead,
    AlreadyFighting,
    LairFull,
    NotLeader,
    NoStone,
    Admitted(Vec<i32>),
}

/// Only the leader brings a group in (the channel leader when in a command
/// channel), the whole group must fit, and members come only from within 1000
/// (3D) of the Heart.
pub(crate) fn try_enter(world: &mut World, player_oid: i32, heart_oid: i32) -> EntryVerdict {
    let inside = players_in_lair(world);
    try_enter_with_occupancy(world, player_oid, heart_oid, inside)
}

pub(crate) fn try_enter_with_occupancy(
    world: &mut World,
    player_oid: i32,
    heart_oid: i32,
    inside: usize,
) -> EntryVerdict {
    use crate::game_loop::party::command_channel as cc;

    match crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) {
        Some(3) => return EntryVerdict::BossDead,
        Some(2) => return EntryVerdict::AlreadyFighting,
        _ => {}
    }
    if inside >= MAX_PEOPLE {
        return EntryVerdict::LairFull;
    }

    let group = cc::party_id_of(world, player_oid)
        .and_then(|pid| cc::cc_id_of_party(world, pid))
        .and_then(|cc_id| {
            let leader = world.command_channels.get(&cc_id)?.leader;
            Some((leader, cc::cc_members(world, cc_id)))
        })
        .or_else(|| crate::game_loop::party::leader_and_members(world, player_oid));
    if let Some((leader, members)) = group {
        if leader != player_oid {
            return EntryVerdict::NotLeader;
        }
        if inventory::count_of(world, player_oid, PORTAL_STONE) == 0 {
            return EntryVerdict::NoStone;
        }
        if members.len() > MAX_PEOPLE - inside {
            return EntryVerdict::LairFull;
        }
        let near: Vec<i32> = members
            .into_iter()
            .filter(|m| {
                crate::game_loop::space::distance::within_3d(world, heart_oid, *m, GATHER_RANGE)
            })
            .collect();
        return EntryVerdict::Admitted(near);
    }

    if inventory::count_of(world, player_oid, PORTAL_STONE) == 0 {
        return EntryVerdict::NoStone;
    }
    EntryVerdict::Admitted(vec![player_oid])
}

fn players_in_lair(world: &World) -> usize {
    let Some(zone) = world.data.zone_data.by_id(LAIR_ZONE_ID) else {
        return 0;
    };
    world
        .clients
        .values()
        .filter(|cs| matches!(cs, crate::game_loop::session::ClientSession::InGame(_)))
        .filter_map(|cs| match cs {
            crate::game_loop::session::ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        })
        .filter(|oid| in_zone(world, *oid, zone))
        .count()
}

const ANTH_JUMP: i32 = 4106;
const ANTH_TAIL: i32 = 4107;
const ANTH_FEAR: i32 = 4108;
const ANTH_DEBUFF: i32 = 4109;
const ANTH_MOUTH: i32 = 4110;
const ANTH_BREATH: i32 = 4111;
const ANTH_NORM_ATTACK: i32 = 4112;
const ANTH_NORM_ATTACK_EX: i32 = 4113;
const ANTH_FEAR_SHORT: i32 = 5092;
const ANTH_METEOR: i32 = 5093;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub skill_id: i32,
    /// Cast with Antharas as its own target: these are areas centred on him.
    pub on_self: bool,
    pub level: i32,
}

const fn on_target(skill_id: i32) -> Choice {
    Choice {
        skill_id,
        on_self: false,
        level: 1,
    }
}
const fn on_self(skill_id: i32) -> Choice {
    Choice {
        on_self: true,
        ..on_target(skill_id)
    }
}
/// Breath Attack is the one skill cast at level 2 (twice the reach of level 1).
const MOUTH_ATTACK: Choice = Choice {
    skill_id: ANTH_MOUTH,
    on_self: false,
    level: 2,
};

fn angle_between(ax: i32, ay: i32, bx: i32, by: i32) -> f64 {
    let deg = f64::from(by - ay).atan2(f64::from(bx - ax)).to_degrees();
    if deg < 0.0 { deg + 360.0 } else { deg }
}

/// The arc is an absolute world angle from Antharas to the target, his heading
/// is ignored; this looks like a bug but is intended.
fn in_arc(dist: f64, angle: f64, near: (f64, f64, f64), far: (f64, f64, f64)) -> bool {
    let (d1, lo1, hi1) = near;
    let (d2, lo2, hi2) = far;
    (dist < d1 && angle < hi1 && angle > lo1) || (dist < d2 && angle < hi2 && angle > lo2)
}

fn tail_arc(dist: f64, angle: f64) -> bool {
    in_arc(dist, angle, (1423.0, 172.0, 188.0), (802.0, 166.0, 194.0))
}

fn debuff_arc(dist: f64, angle: f64) -> bool {
    in_arc(dist, angle, (850.0, 150.0, 210.0), (425.0, 90.0, 270.0))
}

struct HealthBand {
    below: f64,
    mouth_attack: bool,
    debuff: bool,
    jump: bool,
    meteor: i32,
}

#[rustfmt::skip]
const HEALTH_BANDS: [HealthBand; 4] = [
    HealthBand { below: 0.25,          mouth_attack: true,  debuff: true,  jump: true,  meteor: 10 },
    HealthBand { below: 0.5,           mouth_attack: false, debuff: true,  jump: true,  meteor: 7 },
    HealthBand { below: 0.75,          mouth_attack: false, debuff: false, jump: true,  meteor: 5 },
    HealthBand { below: f64::INFINITY, mouth_attack: false, debuff: false, jump: false, meteor: 3 },
];

/// Each roll is taken only after all above it failed, so the percentages are
/// conditional.
pub(crate) fn choose_skill(
    world: &mut World,
    antharas_oid: i32,
    target_oid: i32,
) -> Option<Choice> {
    let (cur, max) = hp_pair(world, antharas_oid)?;
    let (dist, angle) = {
        let a = world
            .objects
            .get_component::<data::model::components::space::Position>(&antharas_oid)?;
        let b = world
            .objects
            .get_component::<data::model::components::space::Position>(&target_oid)?;
        (
            crate::game_loop::space::distance::dist3d_xyz(a.x, a.y, a.z, b.x, b.y, b.z),
            angle_between(a.x, a.y, b.x, b.y),
        )
    };

    let [.., healthiest] = &HEALTH_BANDS;
    let band = HEALTH_BANDS
        .iter()
        .find(|band| cur < max * band.below)
        .unwrap_or(healthiest);
    if band.mouth_attack && world.roll(100) < 30 {
        return Some(MOUTH_ATTACK);
    }
    if world.roll(100) < 80 && tail_arc(dist, angle) {
        return Some(on_self(ANTH_TAIL));
    }
    if band.debuff && world.roll(100) < 40 && debuff_arc(dist, angle) {
        return Some(on_self(ANTH_DEBUFF));
    }
    if band.jump && world.roll(100) < 10 && dist < 1100.0 {
        return Some(on_self(ANTH_JUMP));
    }
    if world.roll(100) < band.meteor {
        return Some(on_target(ANTH_METEOR));
    }
    if world.roll(100) < 6 {
        return Some(on_target(ANTH_BREATH));
    }
    if world.roll(2) == 0 {
        return Some(on_target(ANTH_NORM_ATTACK_EX));
    }
    if world.roll(100) < 5 {
        let long = world.roll(2) == 0;
        return Some(on_target(if long { ANTH_FEAR } else { ANTH_FEAR_SHORT }));
    }
    Some(on_target(ANTH_NORM_ATTACK))
}

pub(crate) fn manage_and_cast(world: &mut World, antharas_oid: i32) {
    if !super::common::may_choose_skill(world, antharas_oid) {
        return;
    }
    let Some(target) = super::boss_threat::take_top_threat_by(world, antharas_oid, top_threat_slot)
    else {
        return;
    };
    let Some(choice) = choose_skill(world, antharas_oid, target) else {
        return;
    };
    let target = if choice.on_self { antharas_oid } else { target };
    crate::game_loop::npc::cast::cast_skill(
        world,
        antharas_oid,
        target,
        choice.skill_id,
        choice.level,
    );
}

/// The secondary slot wins a tie with the primary; the tertiary must strictly
/// beat whichever was taken.
pub(crate) fn top_threat_slot(t: &super::boss_threat::BossThreat) -> usize {
    let [(_, primary), (_, secondary), (_, tertiary)] = t.slots;
    let (mut slot, mut hate) = (0, 0);
    if primary > secondary {
        (slot, hate) = (0, primary);
    } else if secondary > 0 {
        (slot, hate) = (1, secondary);
    }
    if tertiary > hate {
        slot = 2;
    }
    slot
}

pub(crate) fn on_spell_finished(world: &mut World, antharas_oid: i32, skill_id: i32) {
    if skill_id == ANTH_FEAR || skill_id == ANTH_FEAR_SHORT {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(FEAR_USED_DELAY_MS),
            ScheduledTask::AntharasUsedFear { antharas_oid },
        );
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(MANAGE_SKILL_DELAY_MS),
        ScheduledTask::AntharasManageSkill { antharas_oid },
    );
}

pub(crate) fn on_antharas_damage(
    world: &mut World,
    antharas_oid: i32,
    attacker_oid: i32,
    damage: i32,
    is_melee: bool,
) {
    super::combat::touch(world, antharas_oid);

    let in_fight =
        crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) == Some(IN_FIGHT);
    if !in_lair_zone(world, attacker_oid) || !in_fight {
        crate::game_loop::death::teleport_player(
            world,
            attacker_oid,
            INVALID_ATTACK_EXIT.0,
            INVALID_ATTACK_EXIT.1,
            INVALID_ATTACK_EXIT.2,
        );
    }

    super::combat::anti_strider(world, antharas_oid, attacker_oid);

    super::boss_threat::on_boss_damage(world, antharas_oid, attacker_oid, damage, is_melee);
    manage_and_cast(world, antharas_oid);
}

/// Falls open when the zone table is not loaded, so the anti-exploit teleport
/// never misfires.
fn in_lair_zone(world: &World, oid: i32) -> bool {
    super::common::in_boss_zone(world, LAIR_ZONE_ID, oid)
}

fn arm_regen(world: &mut World, antharas_oid: i32) {
    let task = ScheduledTask::AntharasSetRegen { antharas_oid };
    world.schedule_in(MINUTE_TICKS, task);
}

/// The beat survives the idle reset, or a reset Antharas would never regenerate
/// again.
pub(crate) fn handle_set_regen(world: &mut World, antharas_oid: i32) {
    // `is_dead` is also true once he has left the world.
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    if let Some((cur, max)) = hp_pair(world, antharas_oid) {
        let skill_id = REGEN_SKILLS[regen_band(cur, max)];
        if !crate::game_loop::skills::abnormal::has_buff(world, antharas_oid, skill_id)
            && !world
                .objects
                .has_component::<data::model::components::combat::Casting>(&antharas_oid)
        {
            super::boss_threat::cast_boss_skill(world, antharas_oid, antharas_oid, skill_id, true);
        }
    }
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasSetRegen { antharas_oid },
    );
}

fn regen_band(cur: f64, max: f64) -> usize {
    super::combat::hp_quarter(cur, max)
}

pub(crate) fn handle_check_attack(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return;
    }
    let idle = super::combat::idle_ticks(world, antharas_oid);

    if idle >= RESET_IDLE_TICKS {
        reset_fight(world, antharas_oid, false);
        return;
    }
    super::boss_threat::decay_threat(world, antharas_oid);
    manage_and_cast(world, antharas_oid);
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasCheckAttack { antharas_oid },
    );
}

fn reset_fight(world: &mut World, antharas_oid: i32, spare_gms: bool) {
    crate::game_loop::npc::relocate_npc(
        world,
        antharas_oid,
        ANTHARAS_HOME.0,
        ANTHARAS_HOME.1,
        ANTHARAS_HOME.2,
        0,
    );
    crate::game_loop::ai::clear_aggro(world, antharas_oid);
    world
        .objects
        .remove_component::<AntharasMinions>(&antharas_oid);
    world
        .objects
        .remove_component::<super::boss_threat::BossThreat>(&antharas_oid);
    world.objects.remove_component::<Sandstorm>(&antharas_oid);
    world
        .objects
        .remove_component::<CoreAiDisabled>(&antharas_oid);
    for oid in super::common::npcs_in_zone(world, LAIR_ZONE_ID) {
        if oid != antharas_oid {
            crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        }
    }
    for player_oid in players_in_lair_oids(world, LAIR_ZONE_ID) {
        let gm = world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .is_some_and(|p| p.is_gm(&world.data));
        if spare_gms && gm {
            continue;
        }
        teleport_out(world, player_oid);
    }
    crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, DORMANT);
}

pub(crate) fn admin_skip_waiting(world: &mut World) -> &'static str {
    match crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) {
        Some(WAITING) => {
            handle_spawn_timer(world);
            "Antharas: Skipping waiting time ..."
        }
        _ => "Antharas: You can't skip waiting time right now!",
    }
}

pub(crate) fn admin_respawn(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(DEAD) {
        return "Antharas: You can't respawn antharas while antharas is alive!";
    }
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(world, ANTHARAS);
    "Antharas: Antharas has been respawned."
}

pub(crate) fn admin_despawn_minions(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return "Antharas: You can't despawn minions right now!";
    }
    if let Some(antharas) = find_antharas(world)
        && let Some(s) = world
            .objects
            .get_component_mut::<AntharasMinions>(&antharas)
    {
        s.count = 0;
    }
    for oid in lair_minions(world) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
    "Antharas: All minions have been deleted!"
}

pub(crate) fn admin_abort(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return "Antharas: You can't abort fight right now!";
    }
    match find_antharas(world) {
        Some(antharas) => reset_fight(world, antharas, true),
        None => crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, DORMANT),
    }
    "Antharas: Fight has been aborted!"
}

pub(crate) const BOMBER: i32 = 29070;
const BOMBER_DISPEL: i32 = 5042;
const BOMBER_EXPLOSION_RANGE: f64 = 230.0;
const BOMBER_LIFETIME_MS: u64 = 15_000;
const MANAGE_SKILL_DELAY_MS: u64 = 1_000;
const FEAR_USED_DELAY_MS: u64 = 7_000;
const FEAR_COOLDOWN_MS: u64 = 300_000;
const FEAR_MOVE_FIRST_CHECK_MS: u64 = 2_000;
const FEAR_MOVE_RETRY_MS: u64 = 5_000;
const FEAR_MOVE_FORCE_MS: u64 = 1_000;
const MAX_MOVE_RETRIES: i32 = 3;
const FEAR_POINT: (i32, i32, i32) = (177_648, 114_816, -7_735);

const SANDSTORM_POINTS: [(i32, (i32, i32, i32)); 18] = [
    (29077, (177_229, 113_298, -7_735)),
    (29078, (176_707, 113_585, -7_735)),
    (29079, (176_385, 113_889, -7_735)),
    (29080, (176_082, 114_241, -7_735)),
    (29081, (176_066, 114_802, -7_735)),
    (29082, (176_095, 115_313, -7_735)),
    (29083, (176_425, 115_829, -7_735)),
    (29084, (176_949, 116_378, -7_735)),
    (29085, (177_655, 116_402, -7_735)),
    (29086, (178_248, 116_395, -7_735)),
    (29087, (178_706, 115_998, -7_735)),
    (29088, (179_208, 115_452, -7_735)),
    (29089, (179_191, 115_079, -7_735)),
    (29090, (179_221, 114_546, -7_735)),
    (29091, (178_916, 113_925, -7_735)),
    (29092, (178_782, 113_814, -7_735)),
    (29093, (178_419, 113_417, -7_735)),
    (29094, (177_855, 113_282, -7_735)),
];

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sandstorm {
    pub state: u8,
    pub move_retries: i32,
}

pub const SANDSTORM_IDLE: u8 = 0;
pub const SANDSTORM_WALKING: u8 = 1;
pub const SANDSTORM_RAISED: u8 = 2;

fn sandstorm(world: &World, antharas_oid: i32) -> Sandstorm {
    world.comp_or_default(antharas_oid)
}

fn after_ms(world: &mut World, delay_ms: u64, task: ScheduledTask) {
    world.schedule_in(data::model::ticks::ms_to_ticks(delay_ms), task);
}

pub(crate) fn handle_used_fear(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, antharas_oid)
        || crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT)
    {
        return;
    }
    let mut storm = sandstorm(world, antharas_oid);
    if storm.state != SANDSTORM_IDLE {
        return;
    }
    storm.state = SANDSTORM_WALKING;
    world.objects.add_components(&antharas_oid, storm);
    world.objects.add_components(&antharas_oid, CoreAiDisabled);
    crate::game_loop::ai::move_npc_to(
        world,
        antharas_oid,
        FEAR_POINT.0,
        FEAR_POINT.1,
        FEAR_POINT.2,
    );
    after_ms(
        world,
        FEAR_MOVE_FIRST_CHECK_MS,
        ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
    );
    after_ms(
        world,
        FEAR_COOLDOWN_MS,
        ScheduledTask::AntharasFearCooltime { antharas_oid },
    );
}

pub(crate) fn handle_fear_cooltime(world: &mut World, antharas_oid: i32) {
    world.comp_edit(antharas_oid, |s: &mut Sandstorm| s.state = SANDSTORM_IDLE);
}

pub(crate) fn handle_fear_move_timeover(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    let mut storm = sandstorm(world, antharas_oid);
    if storm.state != SANDSTORM_WALKING {
        return;
    }
    let Some(p) = maybe_position(world, antharas_oid) else {
        return;
    };
    if (p.x, p.y) == (FEAR_POINT.0, FEAR_POINT.1) {
        storm.state = SANDSTORM_RAISED;
        storm.move_retries = 0;
        world.objects.add_components(&antharas_oid, storm);
        world
            .objects
            .remove_component::<CoreAiDisabled>(&antharas_oid);
        raise_sandstorm(world);
    } else if storm.move_retries <= MAX_MOVE_RETRIES {
        storm.move_retries += 1;
        world.objects.add_components(&antharas_oid, storm);
        crate::game_loop::ai::move_npc_to(
            world,
            antharas_oid,
            FEAR_POINT.0,
            FEAR_POINT.1,
            FEAR_POINT.2,
        );
        after_ms(
            world,
            FEAR_MOVE_RETRY_MS,
            ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
        );
    } else {
        crate::game_loop::npc::relocate_npc(
            world,
            antharas_oid,
            FEAR_POINT.0,
            FEAR_POINT.1,
            FEAR_POINT.2,
            p.heading,
        );
        after_ms(
            world,
            FEAR_MOVE_FORCE_MS,
            ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
        );
    }
}

/// The invisible spawner NPCs are never placed: their template is read
/// directly.
fn raise_sandstorm(world: &mut World) {
    for (npc_id, (x, y, z)) in SANDSTORM_POINTS {
        let Some(targets) = world.data.npc_data.get(npc_id).map(|t| {
            (1..=6)
                .map(|i| {
                    (
                        t.ai_param_i32(&format!("suicide{i}_x"), 0),
                        t.ai_param_i32(&format!("suicide{i}_y"), 0),
                    )
                })
                .collect::<Vec<_>>()
        }) else {
            continue;
        };
        for (to_x, to_y) in targets {
            let (dx, dy) = crate::game_loop::npc::spawn::random_spawn_offset(world);
            let Some(bomber) =
                crate::game_loop::npc::spawn::spawn_npc_at(world, BOMBER, x + dx, y + dy, z, 0)
            else {
                continue;
            };
            crate::game_loop::npc::introduce_npc(world, bomber);
            after_ms(
                world,
                BOMBER_LIFETIME_MS,
                ScheduledTask::DespawnNpc { npc_oid: bomber },
            );
            crate::game_loop::ai::move_npc_to(world, bomber, to_x, to_y, z);
        }
    }
}

pub(crate) fn bomber_explode(world: &mut World, bomber_oid: i32, killer_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, bomber_oid) {
        return;
    }
    crate::game_loop::npc::cast::cast_skill(world, bomber_oid, bomber_oid, BOMBER_DISPEL, 1);
    crate::game_loop::npc::death::npc_do_die(world, bomber_oid, killer_oid);
}

pub(crate) fn on_bomber_attacked(world: &mut World, bomber_oid: i32, attacker_oid: i32) {
    if crate::game_loop::space::distance::distance_3d(world, bomber_oid, attacker_oid)
        .is_some_and(|d| d < BOMBER_EXPLOSION_RANGE)
    {
        bomber_explode(world, bomber_oid, attacker_oid);
    }
}

pub(crate) fn find_antharas(world: &World) -> Option<i32> {
    crate::game_loop::npc::bosses::grand_boss::find_spawned(world, ANTHARAS)
}

pub(crate) fn heart_enter(
    world: &mut World,
    player_oid: i32,
    heart_oid: i32,
) -> Option<&'static str> {
    match try_enter(world, player_oid, heart_oid) {
        EntryVerdict::BossDead => Some("13001-01.html"),
        EntryVerdict::AlreadyFighting => Some("13001-02.html"),
        EntryVerdict::NoStone => Some("13001-03.html"),
        EntryVerdict::LairFull => Some("13001-04.html"),
        EntryVerdict::NotLeader => Some("13001-05.html"),
        EntryVerdict::Admitted(members) => {
            for member in members {
                let (dx, dy) = (world.roll(700), world.roll(2100));
                crate::game_loop::death::teleport_player(
                    world,
                    member,
                    ENTRY_POINT.0 + dx,
                    ENTRY_POINT.1 + dy,
                    ENTRY_POINT.2,
                );
            }
            // Only the first admission arms the clock; a later party must not
            // restart it.
            if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(WAITING) {
                crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, WAITING);
                arm_entry_clock(world);
            }
            None
        }
    }
}

fn arm_entry_clock(world: &mut World) {
    let wait_secs = world.cfg.grand_boss.antharas_wait_minutes.max(1).to_u64() * 60;
    world.schedule_in(wait_secs * TICKS_PER_SECOND, ScheduledTask::AntharasSpawn);
}

pub(crate) fn handle_spawn_timer(world: &mut World) {
    let Some(oid) = find_antharas(world) else {
        return;
    };
    // A GM may have killed him during the window; a dead boss stays down.
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(WAITING) {
        return;
    }
    crate::game_loop::npc::relocate_npc(
        world,
        oid,
        FIGHT_POINT.0,
        FIGHT_POINT.1,
        FIGHT_POINT.2,
        FIGHT_POINT.3,
    );
    world.objects.add_components(&oid, CoreAiDisabled);
    crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, IN_FIGHT);
    broadcast_to_lair(world, &network::server_packets::play_sound("BS02_A"));
    begin_cinematic(world, oid);
}

pub(crate) fn teleport_out(world: &mut World, player_oid: i32) {
    let (dx, dy) = (world.roll(600), world.roll(1100));
    crate::game_loop::death::teleport_player(
        world,
        player_oid,
        EXIT_POINT.0 + dx,
        EXIT_POINT.1 + dy,
        EXIT_POINT.2,
    );
}

const CUBE: i32 = 31859;
const DEATH_CUBE: (i32, i32, i32) = (177_615, 114_941, -7709);
const CLEAR_ZONE_SECS: u64 = 900;

/// `grand_boss::on_grand_boss_killed` has already set the DEAD status and
/// respawn window.
pub(crate) fn on_antharas_killed(world: &mut World, antharas_oid: i32) {
    for oid in lair_minions(world) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }

    let cam = network::server_packets::special_camera(
        antharas_oid,
        1200,
        20,
        -10,
        0,
        10000,
        13000,
        0,
        0,
        0,
        0,
        0,
    );
    broadcast_to_lair(world, &cam);
    broadcast_to_lair(world, &network::server_packets::play_sound("BS01_D"));

    crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        CUBE,
        DEATH_CUBE.0,
        DEATH_CUBE.1,
        DEATH_CUBE.2,
        0,
    );

    world.scheduler.schedule(
        world.tick + CLEAR_ZONE_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasClearZone,
    );
}

/// Only Behemoths are uncounted on death; Terasques stay counted.
pub(crate) fn on_behemoth_killed(world: &mut World, killer_oid: i32) {
    let killer = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    if !super::common::in_boss_zone_strict(world, LAIR_ZONE_ID, killer) {
        return;
    }
    let Some(antharas) = find_antharas(world) else {
        return;
    };
    if let Some(s) = world
        .objects
        .get_component_mut::<AntharasMinions>(&antharas)
    {
        s.count -= 1;
    }
}

pub(crate) fn on_spawned_from_record(
    world: &mut World,
    antharas_oid: i32,
    status: i32,
    fresh: bool,
) {
    arm_regen(world, antharas_oid);
    if fresh {
        let pkt = network::server_packets::earthquake(
            ANTHARAS_HOME.0,
            ANTHARAS_HOME.1,
            ANTHARAS_HOME.2,
            20,
            10,
        );
        world.broadcast_to_all_online(&pkt);
        return;
    }
    match status {
        WAITING => arm_entry_clock(world),
        IN_FIGHT => {
            world.objects.add_components(
                &antharas_oid,
                super::combat::BossCombat {
                    last_attack_tick: world.tick,
                    ..Default::default()
                },
            );
            begin_waves(world, antharas_oid);
            world.scheduler.schedule(
                world.tick + MINUTE_TICKS,
                ScheduledTask::AntharasCheckAttack { antharas_oid },
            );
        }
        _ => {}
    }
}

/// Only a dead Antharas' nest is cleared: one respawned by an admin must
/// survive the still-armed timer.
pub(crate) fn handle_clear_zone(world: &mut World) {
    if matches!(crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS), Some(s) if s != DEAD)
    {
        return;
    }
    for player_oid in players_in_lair_oids(world, LAIR_ZONE_ID) {
        teleport_out(world, player_oid);
    }
    for oid in super::common::npcs_in_zone(world, LAIR_ZONE_ID) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

fn lair_minions(world: &World) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(LAIR_ZONE_ID) else {
        return Vec::new();
    };
    world
        .npc_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| {
            let is_minion = world
                .objects
                .get_component::<data::model::npc::Npc>(oid)
                .is_some_and(|n| [BEHEMOTH, TERASQUE, BOMBER].contains(&n.npc_id));
            is_minion && in_zone(world, *oid, zone)
        })
        .collect()
}
