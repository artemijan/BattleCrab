use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use data::model::components::combat::{CoreAiDisabled, Immobilized};
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::grand_boss::GrandBoss;

pub const BAIUM: i32 = 29020;
pub const BAIUM_STONE: i32 = 29025;
pub const ARCHANGEL: i32 = 29021;

pub const ANG_VORTEX: i32 = 31862;
pub const TELE_CUBE: i32 = 31842;
pub const FABRIC: i32 = 4295;

const ALIVE: i32 = 0;
const WAITING: i32 = 1;
const IN_FIGHT: i32 = 2;
const DEAD: i32 = 3;

const BAIUM_LOC: (i32, i32, i32, i32) = (116_033, 17_447, 10_107, 40_188);
const BAIUM_GIFT_LOC: (i32, i32, i32) = (115_910, 17_337, 10_105);
const TELEPORT_IN_LOC: (i32, i32, i32) = (114_077, 15_882, 10_078);
const TELEPORT_CUBIC_LOC: (i32, i32, i32) = (115_017, 15_549, 10_090);
const TELEPORT_OUT_LOC: [(i32, i32, i32); 3] = [
    (108_784, 16_000, -4_928),
    (113_824, 10_448, -5_164),
    (115_488, 22_096, -5_168),
];
const BAIUM_PRESENT: i32 = 4136;
const DEATH_SOUND: &str = "BS01_D";

const SOCIAL_WAKE: i32 = 2;
const SOCIAL_STAND: i32 = 3;
const SOCIAL_ROAR: i32 = 1;

const HEAL_OF_BAIUM: i32 = 4135;
const CHECK_ATTACK_TICKS: u64 = 600;
const RESET_IDLE_TICKS: u64 = 18_000;
const HEAL_IDLE_TICKS: u64 = 3_000;
const CLEAR_ZONE_TICKS: u64 = 9_000;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct BaiumWaker {
    pub player_oid: i32,
}

const SELECT_TARGET_TICKS: u64 = 50;
const ARCHANGEL_REACH: f64 = 1000.0;
const ENGAGE_HATE: f64 = 999.0;

const ARCHANGEL_LOC: [(i32, i32, i32, i32); 5] = [
    (115_792, 16_608, 10_136, 0),
    (115_168, 17_200, 10_136, 0),
    (115_780, 15_564, 10_136, 13_620),
    (114_880, 16_236, 10_136, 5_400),
    (114_239, 17_168, 10_136, -1_992),
];

pub(crate) fn spawn_archangels(world: &mut World) {
    for (x, y, z, heading) in ARCHANGEL_LOC {
        crate::game_loop::npc::spawn::spawn_npc_at(world, ARCHANGEL, x, y, z, heading);
    }
    world.scheduler.schedule(
        world.tick + SELECT_TARGET_TICKS,
        ScheduledTask::BaiumSelectTarget,
    );
}

/// `WAITING` comes back as the sleeping stone; `IN_FIGHT` (crash recovery)
/// brings the live boss back with its stored location and HP and its
/// archangels.
pub(crate) fn spawn_from_record(world: &mut World, boss: &GrandBoss) {
    if boss.status == IN_FIGHT {
        let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(
            world,
            BAIUM,
            boss.loc_x,
            boss.loc_y,
            boss.loc_z,
            boss.heading,
        ) else {
            return;
        };
        super::grand_boss::restore_wounds(world, oid, boss);
        spawn_archangels(world);
        arm_combat_watch(world, oid);
        return;
    }

    if boss.status == WAITING {
        crate::game_loop::npc::bosses::grand_boss::set_status(world, BAIUM, ALIVE);
    }
    crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        BAIUM_STONE,
        BAIUM_LOC.0,
        BAIUM_LOC.1,
        BAIUM_LOC.2,
        BAIUM_LOC.3,
    );
}

/// A no-op unless Baium is `ALIVE`, so two raids cannot wake him twice. Returns
/// the live boss's object id.
pub(crate) fn wake_up(world: &mut World, stone_oid: i32, waker_oid: i32) -> Option<i32> {
    if crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) != Some(ALIVE) {
        return None;
    }
    crate::game_loop::npc::bosses::grand_boss::set_status(world, BAIUM, IN_FIGHT);

    despawn(world, stone_oid);

    let oid = crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        BAIUM,
        BAIUM_LOC.0,
        BAIUM_LOC.1,
        BAIUM_LOC.2,
        BAIUM_LOC.3,
    )?;
    world
        .objects
        .add_components(&oid, (Immobilized, CoreAiDisabled));
    world.objects.add_components(
        &oid,
        BaiumWaker {
            player_oid: waker_oid,
        },
    );
    arm_combat_watch(world, oid);

    schedule_beat(world, 0, WAKEUP_DELAY_MS);
    Some(oid)
}

fn arm_combat_watch(world: &mut World, baium_oid: i32) {
    let now = world.tick;
    world.objects.add_components(
        &baium_oid,
        super::combat::BossCombat {
            last_attack_tick: now,
            ..Default::default()
        },
    );
    world.scheduler.schedule(
        world.tick + CHECK_ATTACK_TICKS,
        ScheduledTask::BaiumCheckAttack { baium_oid },
    );
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one thing the beat may do, on its own"
)]
struct CinematicBeat {
    delay_ms: u64,
    social: Option<i32>,
    earthquake: bool,
    port_waker: bool,
    strike_waker: bool,
    spawn_archangels: bool,
}

const WAKEUP_DELAY_MS: u64 = 50;

const BEATS: [CinematicBeat; 6] = [
    CinematicBeat {
        delay_ms: 0,
        social: Some(SOCIAL_WAKE),
        earthquake: false,
        port_waker: false,
        strike_waker: false,
        spawn_archangels: false,
    },
    CinematicBeat {
        delay_ms: 1_950,
        social: None,
        earthquake: true,
        port_waker: false,
        strike_waker: false,
        spawn_archangels: false,
    },
    CinematicBeat {
        delay_ms: 8_000,
        social: Some(SOCIAL_STAND),
        earthquake: false,
        port_waker: false,
        strike_waker: false,
        spawn_archangels: false,
    },
    CinematicBeat {
        delay_ms: 6_000,
        social: None,
        earthquake: false,
        port_waker: true,
        strike_waker: false,
        spawn_archangels: false,
    },
    CinematicBeat {
        delay_ms: 3_000,
        social: None,
        earthquake: false,
        port_waker: false,
        strike_waker: true,
        spawn_archangels: false,
    },
    CinematicBeat {
        delay_ms: 8_000,
        social: None,
        earthquake: false,
        port_waker: false,
        strike_waker: false,
        spawn_archangels: true,
    },
];

fn schedule_beat(world: &mut World, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + (delay_ms * TICKS_PER_SECOND / 1000).max(1),
        ScheduledTask::BaiumCinematic { step },
    );
}

pub(crate) fn handle_cinematic_step(world: &mut World, step: u8) {
    let Some(beat) = BEATS.get(step as usize) else {
        return;
    };
    let Some(baium) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, BAIUM) else {
        return;
    };
    let waker = world
        .objects
        .get_component::<BaiumWaker>(&baium)
        .map(|w| w.player_oid);

    if let Some(action) = beat.social {
        let pkt = network::server_packets::social_action(baium, action);
        broadcast_to_lair(world, &pkt);
    }
    if beat.earthquake {
        if let Some((x, y, z)) = pos_of(world, baium) {
            let quake = network::server_packets::earthquake(x, y, z, 40, 10);
            broadcast_to_lair(world, &quake);
        }
        let sound = network::server_packets::play_sound("BS02_A");
        broadcast_to_lair(world, &sound);
    }
    if beat.port_waker {
        // Whoever is chosen here is treated as "the waker" for the next two
        // beats.
        let chosen = waker
            .filter(|&p| within_port_radius(world, baium, p))
            .or_else(|| random_lair_player(world, baium));
        match chosen {
            Some(p) => {
                crate::game_loop::death::teleport_player(
                    world,
                    p,
                    BAIUM_GIFT_LOC.0,
                    BAIUM_GIFT_LOC.1,
                    BAIUM_GIFT_LOC.2,
                );
                world
                    .objects
                    .add_components(&baium, BaiumWaker { player_oid: p });
            }
            None => {
                world.objects.remove_component::<BaiumWaker>(&baium);
            }
        }
    }
    if beat.strike_waker {
        if let Some(p) = waker.filter(|&p| within_port_radius(world, baium, p)) {
            let roar = network::server_packets::social_action(baium, SOCIAL_ROAR);
            broadcast_to_lair(world, &roar);
            let name = crate::game_loop::helpers::player_name_or_empty(world, p);
            crate::game_loop::npc::say::npc_say_param(
                world,
                baium,
                HOW_DARE_YOU_WAKE_ME,
                Some(&name),
            );
            super::boss_threat::cast_boss_skill(world, baium, p, BAIUM_PRESENT, false);
        }
        if world.cfg.grand_boss.baium_recognize_hero {
            let inside = super::common::players_in_lair_oids(world, BAIUM_ZONE_ID);
            if let Some(hero) = super::common::first_hero_name(world, &inside) {
                let pkt = network::server_packets::ex_show_screen_message_npc_string(
                    YOU_DARE_CHALLENGE_ME,
                    2,
                    4000,
                    &[&hero],
                );
                broadcast_to_lair(world, &pkt);
            }
        }
    }
    if beat.spawn_archangels {
        if crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) != Some(IN_FIGHT) {
            return;
        }
        world.objects.remove_component::<Immobilized>(&baium);
        world.objects.remove_component::<CoreAiDisabled>(&baium);
        spawn_archangels(world);
        let target = waker
            .filter(|&p| !crate::game_loop::helpers::is_dead(world, p))
            .or_else(|| random_lair_player(world, baium));
        if let Some(p) = target {
            crate::game_loop::npc::minions::add_hate(world, baium, p, ENGAGE_HATE);
        }
    }

    if let Some(next) = BEATS.get(step as usize + 1) {
        schedule_beat(world, step + 1, next.delay_ms);
    }
}

const PLAYER_PORT_RADIUS: f64 = 16_000.0;
const RANDOM_PLAYER_RANGE: f64 = 2_000.0;

fn within_port_radius(world: &World, baium: i32, player: i32) -> bool {
    crate::game_loop::space::distance::within_3d(world, baium, player, PLAYER_PORT_RADIUS)
}

/// The first match the scan yields, not the nearest.
fn random_lair_player(world: &mut World, baium: i32) -> Option<i32> {
    player_in_range(world, baium, RANDOM_PLAYER_RANGE, false)
}

fn broadcast_to_lair(world: &World, pkt: &[u8]) {
    crate::game_loop::space::zones::broadcast_to_zone(world, BAIUM_ZONE_ID, pkt);
}

/// Archangel target picks are gated on this zone, or they lock onto players on
/// the tower floor below the lobby.
const BAIUM_ZONE_ID: i32 = 70051;
const HOW_DARE_YOU_WAKE_ME: i32 = 22_937;
const YOU_DARE_CHALLENGE_ME: i32 = 1_000_521;

/// Falls open when the zone table is not loaded.
fn inside_baium_zone(world: &World, oid: i32) -> bool {
    super::common::in_boss_zone(world, BAIUM_ZONE_ID, oid)
}

/// Archangels are passive, so without this beat they never engage. With no
/// target they regroup on Baium and never attack him.
pub(crate) fn handle_select_target(world: &mut World) {
    let Some(baium) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, BAIUM) else {
        if crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) != Some(DEAD) {
            for angel in archangels(world) {
                despawn(world, angel);
            }
        }
        return;
    };
    let baium_pos = pos_of(world, baium);
    for angel in archangels(world) {
        let most_hated = world
            .objects
            .get_component::<data::model::npc::AggroList>(&angel)
            .and_then(data::model::npc::AggroList::most_hated);
        let keep = most_hated.filter(|&p| is_living_lair_player(world, p));
        let target = match keep {
            Some(p) => Some(p),
            None => player_in_range(world, angel, ARCHANGEL_REACH, true),
        };
        if let Some(player) = target {
            if most_hated != Some(player) {
                crate::game_loop::ai::clear_aggro(world, angel);
            }
            crate::game_loop::npc::minions::add_hate(world, angel, player, ENGAGE_HATE);
        } else {
            // The departed player's hate must be cleared, or the attack think
            // keeps chasing them.
            crate::game_loop::ai::clear_aggro(world, angel);
            if let Some((x, y, z)) = baium_pos {
                crate::game_loop::ai::move_npc_to(world, angel, x, y, z);
            }
        }
    }
    world.scheduler.schedule(
        world.tick + SELECT_TARGET_TICKS,
        ScheduledTask::BaiumSelectTarget,
    );
}

fn archangels(world: &World) -> Vec<i32> {
    world
        .npcs_with_id(ARCHANGEL)
        .iter()
        .copied()
        .filter(|oid| !crate::game_loop::helpers::is_dead(world, *oid))
        .collect()
}

fn despawn(world: &mut World, oid: i32) {
    crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
}

fn is_living_lair_player(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_some()
        && !crate::game_loop::helpers::is_dead(world, oid)
        && inside_baium_zone(world, oid)
}

fn player_in_range(world: &mut World, from: i32, range: f64, nearest: bool) -> Option<i32> {
    let origin = maybe_position(world, from)?;
    let World { objects, data, .. } = &mut *world;
    let zone = data.zone_data.by_id(BAIUM_ZONE_ID);
    let mut best: Option<(i32, f64)> = None;
    objects.for_each_mut::<(&data::model::Player, &Position, &Vitals)>(|(p, pos, v)| {
        if v.dead {
            return;
        }
        if zone.is_some_and(|z| !z.contains(pos.x, pos.y, pos.z)) {
            return;
        }
        let dz = f64::from(pos.z - origin.z);
        let d2 = pos.distance_2d(&origin);
        let d = (d2 * d2 + dz * dz).sqrt();
        if d <= range && best.is_none_or(|(_, bd)| nearest && d < bd) {
            best = Some((p.object_id, d));
        }
    });
    best.map(|(oid, _)| oid)
}

pub(crate) fn on_baium_damage(
    world: &mut World,
    baium_oid: i32,
    attacker_oid: i32,
    damage: i32,
    is_melee: bool,
) {
    super::combat::touch(world, baium_oid);
    super::boss_threat::on_boss_damage(world, baium_oid, attacker_oid, damage, is_melee);
    manage_and_cast(world, baium_oid);
}

/// Only players and their summons are seated: an archangel in a slot would make
/// Baium aim casts the cast refuses.
pub(crate) fn on_creature_see(world: &mut World, baium_oid: i32, creature: i32) {
    if !inside_baium_zone(world, creature) {
        return;
    }
    let player = world
        .objects
        .get_component::<data::model::Player>(&creature)
        .map(|p| p.class_id);
    let is_summon = crate::game_loop::servitor::owner_of(world, creature).is_some();
    if player.is_none() && !is_summon {
        return;
    }
    let Some((cur, max)) = crate::game_loop::helpers::hp_pair(world, baium_oid) else {
        return;
    };
    let cleric =
        player.is_some_and(|class_id| world.data.categories.contains("CLERIC_GROUP", class_id));
    let (damage, aggro) = if !cleric {
        (10_000, 1_000)
    } else if cur < max * 0.25 {
        (10_000, 10_000)
    } else if cur < max * 0.5 {
        (10_000, 6_000)
    } else if cur < max * 0.75 {
        (10_000, 3_000)
    } else {
        (10_000, 2_000)
    };
    super::boss_threat::refresh_threat(world, baium_oid, creature, damage, aggro);
    manage_and_cast(world, baium_oid);
}

const MANAGE_SKILLS_DELAY_MS: u64 = 1_000;

pub(crate) fn on_spell_finished(world: &mut World, baium_oid: i32) {
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(MANAGE_SKILLS_DELAY_MS),
        ScheduledTask::BaiumManageSkills { baium_oid },
    );
    if !crate::game_loop::helpers::is_dead(world, baium_oid) && !inside_baium_zone(world, baium_oid)
    {
        crate::game_loop::npc::relocate_npc(
            world,
            baium_oid,
            BAIUM_LOC.0,
            BAIUM_LOC.1,
            BAIUM_LOC.2,
            BAIUM_LOC.3,
        );
    }
}

const SPEAR_ATTACK: i32 = 4132;
const ANGEL_HEAL: i32 = 4133;
const SPEAR_REACH: f64 = 1000.0;

pub(crate) fn on_archangel_attacked(world: &mut World, angel: i32, attacker: i32) {
    if let Some(baium) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, BAIUM) {
        super::combat::touch(world, baium);
    }
    if world.roll(100) < 10 {
        let most_hated = world
            .objects
            .get_component::<data::model::npc::AggroList>(&angel)
            .and_then(data::model::npc::AggroList::most_hated)
            .filter(|&m| {
                crate::game_loop::space::distance::distance_3d(world, angel, m)
                    .is_some_and(|d| d < SPEAR_REACH)
                    && inside_baium_zone(world, m)
            });
        let target = most_hated.or_else(|| inside_baium_zone(world, attacker).then_some(attacker));
        if let Some(t) = target {
            crate::game_loop::npc::cast::cast_skill(world, angel, t, SPEAR_ATTACK, 1);
        }
    }
    let hurt = world
        .objects
        .get_component::<Vitals>(&angel)
        .is_some_and(|v| v.cur_hp / f64::from(v.max_hp) < 0.5);
    if world.roll(100) < 5 && hurt {
        crate::game_loop::npc::cast::cast_skill(world, angel, angel, ANGEL_HEAL, 1);
    }
}

const BAIUM_ATTACK: i32 = 4127;
const ENERGY_WAVE: i32 = 4128;
const EARTH_QUAKE: i32 = 4129;
const THUNDERBOLT: i32 = 4130;
const GROUP_HOLD: i32 = 4131;

pub(crate) fn manage_skills(world: &mut World, baium_oid: i32) -> Option<(i32, i32)> {
    let target = super::boss_threat::take_top_threat(world, baium_oid)?;
    let skill = choose_skill(world, baium_oid);
    Some((target, skill))
}

pub(crate) fn manage_and_cast(world: &mut World, baium_oid: i32) {
    if !super::common::may_choose_skill(world, baium_oid) {
        return;
    }
    let Some((target, skill_id)) = manage_skills(world, baium_oid) else {
        return;
    };
    super::boss_threat::cast_boss_skill(world, baium_oid, target, skill_id, false);
}

fn choose_skill(world: &mut World, baium_oid: i32) -> i32 {
    let (cur, max) = match world.objects.get_component::<Vitals>(&baium_oid) {
        Some(v) => (v.cur_hp, f64::from(v.max_hp)),
        None => return BAIUM_ATTACK,
    };
    let pool: &[i32] = if cur > max * 0.75 {
        &[ENERGY_WAVE, EARTH_QUAKE]
    } else if cur > max * 0.5 {
        &[GROUP_HOLD, ENERGY_WAVE, EARTH_QUAKE]
    } else {
        &[THUNDERBOLT, GROUP_HOLD, ENERGY_WAVE, EARTH_QUAKE]
    };
    for skill in pool {
        if world.roll(100) < 10 {
            return *skill;
        }
    }
    BAIUM_ATTACK
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOutcome {
    /// Checked before the fabric, so a player without one still sees this.
    Dead,
    InFight,
    NoFabric,
    Admitted,
}

/// Dead and in-fight are read before the fabric check.
pub(crate) fn entry_outcome(world: &World, has_fabric: bool) -> EntryOutcome {
    match crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) {
        Some(DEAD) => EntryOutcome::Dead,
        Some(IN_FIGHT) => EntryOutcome::InFight,
        _ if !has_fabric => EntryOutcome::NoFabric,
        _ => EntryOutcome::Admitted,
    }
}

pub(crate) fn teleport_in_loc() -> (i32, i32, i32) {
    TELEPORT_IN_LOC
}

pub(crate) fn random_exit(world: &mut World) -> (i32, i32, i32) {
    let (x, y, z) = *world.pick(&TELEPORT_OUT_LOC);
    (x + world.roll(100), y + world.roll(100), z)
}

pub(crate) fn on_baium_killed(world: &mut World) {
    crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        TELE_CUBE,
        TELEPORT_CUBIC_LOC.0,
        TELEPORT_CUBIC_LOC.1,
        TELEPORT_CUBIC_LOC.2,
        0,
    );
    let roar = network::server_packets::play_sound(DEATH_SOUND);
    broadcast_to_lair(world, &roar);
    world
        .scheduler
        .schedule(world.tick + CLEAR_ZONE_TICKS, ScheduledTask::BaiumClearZone);
}

pub(crate) fn handle_check_attack(world: &mut World, baium_oid: i32) {
    // A beat of a Baium who is no longer the live one must stop, or a fight
    // woken soon after runs two beats.
    if crate::game_loop::npc::bosses::grand_boss::find_alive(world, BAIUM) != Some(baium_oid) {
        return;
    }
    let idle = super::combat::idle_ticks(world, baium_oid);

    if idle >= RESET_IDLE_TICKS {
        back_to_sleep(world);
        return;
    }

    if idle >= HEAL_IDLE_TICKS && wounded_below(world, baium_oid, 0.75) {
        super::boss_threat::cast_boss_skill(world, baium_oid, baium_oid, HEAL_OF_BAIUM, true);
    }
    world.scheduler.schedule(
        world.tick + CHECK_ATTACK_TICKS,
        ScheduledTask::BaiumCheckAttack { baium_oid },
    );
}

fn back_to_sleep(world: &mut World) {
    clear_zone(world);
    crate::game_loop::npc::bosses::grand_boss::set_status(world, BAIUM, ALIVE);
    crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        BAIUM_STONE,
        BAIUM_LOC.0,
        BAIUM_LOC.1,
        BAIUM_LOC.2,
        BAIUM_LOC.3,
    );
}

pub(crate) fn admin_respawn(world: &mut World) -> Option<&'static str> {
    let dead = crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) == Some(DEAD);
    if dead {
        crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(world, BAIUM);
    }
    (!dead).then_some("Baium: You cannot respawn Baium while Baium is alive!")
}

pub(crate) fn admin_abort(world: &mut World) -> &'static str {
    let fighting =
        crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) == Some(IN_FIGHT);
    if fighting {
        back_to_sleep(world);
        "Baium: Aborting fight!"
    } else {
        "Baium: You cannot abort attack right now!"
    }
}

pub(crate) fn admin_despawn_minions(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM) != Some(IN_FIGHT) {
        return "Baium: You cannot despawn archangels right now!";
    }
    for angel in archangels(world) {
        if inside_baium_zone(world, angel) {
            despawn(world, angel);
        }
    }
    "Baium: All archangels has been deleted!"
}

fn wounded_below(world: &World, oid: i32, fraction: f64) -> bool {
    world
        .objects
        .get_component::<Vitals>(&oid)
        .is_some_and(|v| v.cur_hp < f64::from(v.max_hp) * fraction)
}

/// Leaves the lair alone if Baium is no longer dead (an admin respawned him).
pub(crate) fn handle_clear_zone_timer(world: &mut World) {
    if matches!(crate::game_loop::npc::bosses::grand_boss::status(world, BAIUM), Some(s) if s != DEAD)
    {
        return;
    }
    clear_zone(world);
}

pub(crate) fn clear_zone(world: &mut World) {
    let mut npcs = Vec::new();
    world
        .objects
        .for_each_mut::<&data::model::npc::Npc>(|n| npcs.push(n.object_id));
    for oid in npcs {
        if inside_baium_zone(world, oid) {
            despawn(world, oid);
        }
    }

    let mut players = Vec::new();
    world
        .objects
        .for_each_mut::<&data::model::Player>(|p| players.push(p.object_id));
    for oid in players {
        if inside_baium_zone(world, oid) {
            let (x, y, z) = random_exit(world);
            crate::game_loop::death::teleport_player(world, oid, x, y, z);
        }
    }
}
