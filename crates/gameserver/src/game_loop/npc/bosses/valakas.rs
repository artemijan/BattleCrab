//! Status: 0 `DORMANT` (entry open), 1 `WAITING` (30 min entry window), 2
//! `FIGHTING` (locked), 3 `DEAD` (locked).

use crate::game_loop::character::inventory;
use crate::game_loop::npc::bosses::common::players_in_lair_oids;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use data::model::components::space::Position;

pub const VALAKAS: i32 = 29028;

const BOSS_ZONE_ID: i32 = 12010;

const ATTACKER_REMOVE: (i32, i32, i32) = (150_037, -57_255, -2_976);

const VALAKAS_HOME: (i32, i32, i32) = (-105_200, -253_104, -15_264);
pub(crate) const VALAKAS_HIDE: (i32, i32, i32) = (220_963, -104_895, -1_620);
const VALAKAS_REGENERATION: i32 = 4691;
const REGEN_TICK_TICKS: u64 = 600;
const INACTIVITY_TICKS: u64 = 9_000;

const LAVA_SKIN: i32 = 4680;
const REGULAR_SKILLS: [i32; 4] = [4681, 4682, 4683, 4689];
const LOWHP_SKILLS: [i32; 5] = [4681, 4682, 4683, 4689, 4690];
const AOE_SKILLS: [i32; 7] = [4683, 4684, 4685, 4686, 4688, 4689, 4690];

const SKILL_TASK_TICKS: u64 = 20;
const SURROUND_RANGE: f64 = 1200.0;
const SURROUND_COUNT: usize = 20;
const MIN_CAST_RANGE: i32 = 600;
const ROAM_OFFSET: i32 = 1_400;

pub const DORMANT: i32 = 0;
pub const WAITING: i32 = 1;
pub const FIGHTING: i32 = 2;
#[allow(dead_code)]
pub const DEAD: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackVerdict {
    KilledForAttackingFromOutside,
    RemovedNotFighting,
    Allowed,
}

/// The zone check comes first: an outside attacker dies whatever the boss's
/// status.
pub(crate) fn on_valakas_attacked(
    world: &mut World,
    valakas_oid: i32,
    hitter_oid: i32,
) -> AttackVerdict {
    let attacker_oid = crate::game_loop::combat::pvp::acting_player(world, hitter_oid);
    if world
        .objects
        .get_component::<data::model::Player>(&attacker_oid)
        .is_none()
    {
        return AttackVerdict::Allowed;
    }

    if !attacker_in_lair(world, attacker_oid) {
        // Self-inflicted, so it carries no PvP or karma consequence.
        crate::game_loop::death::player_do_die(world, attacker_oid, attacker_oid);
        return AttackVerdict::KilledForAttackingFromOutside;
    }

    if crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) != Some(FIGHTING) {
        let (x, y, z) = ATTACKER_REMOVE;
        crate::game_loop::death::teleport_player(world, attacker_oid, x, y, z);
        return AttackVerdict::RemovedNotFighting;
    }

    if super::combat::strider_needs_debuff(world, attacker_oid) {
        cast_debuff(world, valakas_oid, attacker_oid);
    }

    super::combat::touch(world, valakas_oid);

    AttackVerdict::Allowed
}

pub(crate) fn handle_regen(world: &mut World, valakas_oid: i32) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) != Some(FIGHTING) {
        return;
    }

    if super::combat::idle_ticks(world, valakas_oid) >= INACTIVITY_TICKS {
        crate::game_loop::npc::relocate_npc(
            world,
            valakas_oid,
            VALAKAS_HOME.0,
            VALAKAS_HOME.1,
            VALAKAS_HOME.2,
            0,
        );
        crate::game_loop::ai::clear_aggro(world, valakas_oid);
        crate::game_loop::npc::bosses::grand_boss::set_status(world, VALAKAS, DORMANT);
        world.valakas_entry_count = 0;
        helpers::restore_hp_mp(world, valakas_oid);
        handle_remove_players(world);
        return;
    }

    if let Some((cur, max)) = helpers::hp_pair(world, valakas_oid) {
        let level = regen_level(cur, max);
        if regen_level_worn(world, valakas_oid) != level {
            crate::game_loop::npc::cast::cast_skill(
                world,
                valakas_oid,
                valakas_oid,
                VALAKAS_REGENERATION,
                level,
            );
        }
    }
    world.scheduler.schedule(
        world.tick + REGEN_TICK_TICKS,
        ScheduledTask::ValakasRegen { valakas_oid },
    );
}

fn regen_level(cur: f64, max: f64) -> i32 {
    super::combat::hp_quarter(cur, max).to_i32() + 1
}

fn regen_level_worn(world: &World, valakas_oid: i32) -> i32 {
    crate::game_loop::skills::effects::maybe_buff_level(world, valakas_oid, VALAKAS_REGENERATION)
        .unwrap_or(0)
}

fn attacker_in_lair(world: &World, attacker_oid: i32) -> bool {
    super::common::in_boss_zone_strict(world, BOSS_ZONE_ID, attacker_oid)
}

fn cast_debuff(world: &mut World, caster_oid: i32, target_oid: i32) {
    let Some(skill) = skills::skill_by_id(world, super::combat::ANTI_STRIDER, 1) else {
        return;
    };
    skills::effects::apply_continuous_effects(world, caster_oid, target_oid, &skill, None);
}

pub(crate) fn handle_skill_task(world: &mut World, valakas_oid: i32) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) != Some(FIGHTING) {
        return;
    }
    call_skill_ai(world, valakas_oid);
    world.scheduler.schedule(
        world.tick + SKILL_TASK_TICKS,
        ScheduledTask::ValakasSkillTask { valakas_oid },
    );
}

fn call_skill_ai(world: &mut World, valakas_oid: i32) {
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&valakas_oid)
    {
        return;
    }

    let current = world
        .objects
        .get_component::<super::combat::BossCombat>(&valakas_oid)
        .map_or(0, |c| c.actual_victim);
    let keep = current != 0
        && !helpers::is_dead(world, current)
        && in_surrounding_region(world, valakas_oid, current)
        && world.roll(10) != 0;
    let victim = if keep {
        current
    } else {
        random_target(world, valakas_oid)
    };
    if let Some(c) = world
        .objects
        .get_component_mut::<super::combat::BossCombat>(&valakas_oid)
    {
        c.actual_victim = victim;
    }

    if victim == 0 {
        if world.roll(10) == 0
            && let Some(p) = maybe_position(world, valakas_oid)
        {
            let x = p.x + world.roll(ROAM_OFFSET * 2 + 1) - ROAM_OFFSET;
            let y = p.y + world.roll(ROAM_OFFSET * 2 + 1) - ROAM_OFFSET;
            crate::game_loop::npc::ai::movement::walk_if_clear(world, valakas_oid, &p, x, y);
        }
        return;
    }

    let skill_id = choose_skill(world, valakas_oid);
    let cast_range = world
        .data
        .skill_data
        .get(skill_id, 1)
        .map_or(0, |s| s.cast_range)
        .max(MIN_CAST_RANGE);

    if crate::game_loop::space::distance::within_3d_collision(
        world,
        valakas_oid,
        victim,
        f64::from(cast_range),
    ) {
        super::boss_threat::cast_boss_skill(world, valakas_oid, victim, skill_id, false);
    } else if let Some(p) = maybe_position(world, victim) {
        crate::game_loop::ai::move_npc_to(world, valakas_oid, p.x, p.y, p.z);
    }
}

fn choose_skill(world: &mut World, valakas_oid: i32) -> i32 {
    let (cur, max) = helpers::hp_pair(world, valakas_oid).unwrap_or((1.0, 1.0));
    // Truncated to a whole percent, so 50.9% is below the regular band.
    let hp_percent = ((cur / max) * 100.0).to_i32();

    if hp_percent < 75
        && world.roll(150) == 0
        && !crate::game_loop::skills::abnormal::has_buff(world, valakas_oid, LAVA_SKIN)
    {
        return LAVA_SKIN;
    }
    if players_within(world, valakas_oid, SURROUND_RANGE) >= SURROUND_COUNT {
        return *world.pick(&AOE_SKILLS);
    }
    if hp_percent > 50 {
        *world.pick(&REGULAR_SKILLS)
    } else {
        *world.pick(&LOWHP_SKILLS)
    }
}

/// Not limited to the lair.
fn random_target(world: &mut World, valakas_oid: i32) -> i32 {
    use data::model::components::player::AdminFlags;
    use data::model::components::summons::ServitorOf;
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, valakas_oid) else {
        return 0;
    };
    let instance = helpers::instance_of(world, valakas_oid);
    let mut alive: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&oid| {
            !world
                .objects
                .get_component::<AdminFlags>(&oid)
                .is_some_and(|f| f.hidden)
        })
        .collect();
    alive.extend(
        world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|oid| world.objects.has_component::<ServitorOf>(oid)),
    );
    alive.retain(|&oid| {
        !helpers::is_dead(world, oid) && helpers::instance_of(world, oid) == instance
    });
    if alive.is_empty() {
        return 0;
    }
    *world.pick(&alive)
}

fn in_surrounding_region(world: &World, valakas_oid: i32, oid: i32) -> bool {
    let cell = |oid| crate::game_loop::space::position::region_cell_of(world, oid);
    matches!((cell(valakas_oid), cell(oid)), (Some(a), Some(b)) if data::model::region::regions_adjacent(a, b))
}

fn players_within(world: &World, valakas_oid: i32, range: f64) -> usize {
    let Some(origin) = maybe_position(world, valakas_oid) else {
        return 0;
    };
    players_in_lair_oids(world, BOSS_ZONE_ID)
        .into_iter()
        .filter(|&oid| {
            world
                .objects
                .get_component::<Position>(&oid)
                .is_some_and(|p| p.distance_2d(&origin) <= range)
        })
        .count()
}

const VALAKAS_LAIR: (i32, i32, i32) = (212_852, -114_842, -1_632);

/// Each beat is `(delay ms from start, camera args)`; the args include `range`,
/// which the wire drops. The last beat has no camera: it flips the status to
/// `FIGHTING`.
const CINEMATIC: [(u64, Option<[i32; 11]>); 10] = [
    (
        1_700,
        Some([1800, 180, -1, 1500, 15000, 10000, 0, 0, 1, 0, 0]),
    ),
    (
        3_200,
        Some([1300, 180, -5, 3000, 15000, 10000, 0, -5, 1, 0, 0]),
    ),
    (
        6_500,
        Some([500, 180, -8, 600, 15000, 10000, 0, 60, 1, 0, 0]),
    ),
    (
        9_400,
        Some([800, 180, -8, 2700, 15000, 10000, 0, 30, 1, 0, 0]),
    ),
    (
        12_100,
        Some([200, 250, 70, 0, 15000, 10000, 30, 80, 1, 0, 0]),
    ),
    (
        12_430,
        Some([1100, 250, 70, 2500, 15000, 10000, 30, 80, 1, 0, 0]),
    ),
    (
        15_430,
        Some([700, 150, 30, 0, 15000, 10000, -10, 60, 1, 0, 0]),
    ),
    (
        16_830,
        Some([1200, 150, 20, 2900, 15000, 10000, -10, 30, 1, 0, 0]),
    ),
    (
        23_530,
        Some([750, 170, -10, 3400, 15000, 4000, 10, -15, 1, 0, 0]),
    ),
    (26_000, None),
];

/// Every beat is scheduled from the start of the sequence, not chained.
pub(crate) fn begin_cinematic(world: &mut World, valakas_oid: i32) {
    let heading = maybe_position(world, valakas_oid).map_or(0, |p| p.heading);
    crate::game_loop::npc::relocate_npc(
        world,
        valakas_oid,
        VALAKAS_LAIR.0,
        VALAKAS_LAIR.1,
        VALAKAS_LAIR.2,
        heading,
    );
    broadcast_to_lair(world, &network::server_packets::play_music("BS03_A"));
    broadcast_to_lair(
        world,
        &network::server_packets::social_action(valakas_oid, 3),
    );
    for (i, (delay_ms, _)) in CINEMATIC.iter().enumerate() {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(*delay_ms).max(1),
            ScheduledTask::ValakasCinematic {
                valakas_oid,
                step: i.to_u8(),
            },
        );
    }
}

fn broadcast_camera(world: &mut World, valakas_oid: i32, a: [i32; 11]) {
    let pkt = network::server_packets::special_camera(
        valakas_oid,
        a[0],
        a[1],
        a[2],
        a[3],
        a[4],
        a[5],
        a[6],
        a[7],
        a[8],
        a[9],
        a[10],
    );
    broadcast_to_lair(world, &pkt);
}

pub(crate) fn handle_cinematic_step(world: &mut World, valakas_oid: i32, step: u8) {
    let Some((_, camera)) = CINEMATIC.get(step as usize).copied() else {
        return;
    };
    if let Some(a) = camera {
        broadcast_camera(world, valakas_oid, a);
    } else {
        crate::game_loop::npc::bosses::grand_boss::set_status(world, VALAKAS, FIGHTING);
        crate::game_loop::npc::set_invul(world, valakas_oid, false);
        if world.cfg.grand_boss.valakas_recognize_hero {
            let inside = super::common::players_in_lair_oids(world, BOSS_ZONE_ID);
            if let Some(pkt) = super::common::hero_greeting(world, &inside) {
                broadcast_to_lair(world, &pkt);
            }
        }
        begin_fight_tasks(world, valakas_oid);
    }
}

fn begin_fight_tasks(world: &mut World, valakas_oid: i32) {
    world.objects.add_components(
        &valakas_oid,
        super::combat::BossCombat {
            last_attack_tick: world.tick,
            actual_victim: 0,
        },
    );
    world.scheduler.schedule(
        world.tick + REGEN_TICK_TICKS,
        ScheduledTask::ValakasRegen { valakas_oid },
    );
    world.scheduler.schedule(
        world.tick + SKILL_TASK_TICKS,
        ScheduledTask::ValakasSkillTask { valakas_oid },
    );
}

const CUBE: i32 = 31759;

const CUBE_LIFETIME_TICKS: u64 = 900_000 / 100;

const TELEPORT_CUBE_LOCATIONS: [(i32, i32, i32); 15] = [
    (214_880, -116_144, -1_644),
    (213_696, -116_592, -1_644),
    (212_112, -116_688, -1_644),
    (211_184, -115_472, -1_664),
    (210_336, -114_592, -1_644),
    (211_360, -113_904, -1_644),
    (213_152, -112_352, -1_644),
    (214_032, -113_232, -1_644),
    (214_752, -114_592, -1_644),
    (209_824, -115_568, -1_421),
    (210_528, -112_192, -1_403),
    (213_120, -111_136, -1_408),
    (215_184, -111_504, -1_392),
    (215_456, -117_328, -1_392),
    (213_200, -118_160, -1_424),
];

const DEATH_CINEMATIC: [(u64, [i32; 11]); 8] = [
    (300, [2000, 130, -1, 0, 15000, 10000, 0, 0, 1, 1, 0]),
    (600, [1100, 210, -5, 3000, 15000, 10000, -13, 0, 1, 1, 0]),
    (3_800, [1300, 200, -8, 3000, 15000, 10000, 0, 15, 1, 1, 0]),
    (8_200, [1000, 190, 0, 500, 15000, 10000, 0, 10, 1, 1, 0]),
    (8_700, [1700, 120, 0, 2500, 15000, 10000, 12, 40, 1, 1, 0]),
    (13_300, [1700, 20, 0, 700, 15000, 10000, 10, 10, 1, 1, 0]),
    (14_000, [1700, 10, 0, 1000, 15000, 10000, 20, 70, 1, 1, 0]),
    (16_500, [1700, 10, 0, 300, 15000, 250, 20, -20, 1, 1, 0]),
];

const REMOVE_PLAYERS_SECS: u64 = 900;

pub(crate) fn on_valakas_killed(world: &mut World, valakas_oid: i32) {
    broadcast_to_lair(world, &network::server_packets::play_music("B03_D"));
    let open = network::server_packets::special_camera(
        valakas_oid,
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
    broadcast_to_lair(world, &open);

    for (i, (delay_ms, _)) in DEATH_CINEMATIC.iter().enumerate() {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(*delay_ms).max(1),
            ScheduledTask::ValakasDeathCinematic {
                valakas_oid,
                step: i.to_u8(),
            },
        );
    }
}

pub(crate) fn handle_death_cinematic_step(world: &mut World, valakas_oid: i32, step: u8) {
    let Some((_, a)) = DEATH_CINEMATIC.get(step as usize).copied() else {
        return;
    };
    broadcast_camera(world, valakas_oid, a);

    if step as usize == DEATH_CINEMATIC.len() - 1 {
        for (x, y, z) in TELEPORT_CUBE_LOCATIONS {
            // The cubes carry their own 15-minute lifetime, or the next fight
            // adds fifteen more on top.
            if let Some(cube) = crate::game_loop::npc::spawn::spawn_npc_at(world, CUBE, x, y, z, 0)
            {
                world.scheduler.schedule(
                    world.tick + CUBE_LIFETIME_TICKS,
                    ScheduledTask::DespawnNpc { npc_oid: cube },
                );
            }
        }
        world.scheduler.schedule(
            world.tick + REMOVE_PLAYERS_SECS * TICKS_PER_SECOND,
            ScheduledTask::ValakasRemovePlayers,
        );
    }
}

/// Everyone goes to the nearest town, not to the cube's exit.
pub(crate) fn handle_remove_players(world: &mut World) {
    for player_oid in players_in_lair_oids(world, BOSS_ZONE_ID) {
        crate::game_loop::death::teleport_to_town(world, player_oid, 0);
    }
}

const GROUND_ZONE_ID: i32 = 13010;

pub(crate) fn on_spell_finished(world: &mut World, valakas_oid: i32) {
    if world.data.zone_data.by_id(GROUND_ZONE_ID).is_none()
        || super::common::in_boss_zone_strict(world, GROUND_ZONE_ID, valakas_oid)
    {
        return;
    }
    let (x, y, z) = VALAKAS_LAIR;
    crate::game_loop::npc::relocate_npc(world, valakas_oid, x, y, z, 0);
}

fn broadcast_to_lair(world: &World, pkt: &[u8]) {
    crate::game_loop::space::zones::broadcast_to_zone(world, BOSS_ZONE_ID, pkt);
}

pub const MAX_PEOPLE: u32 = 200;
pub const VACUALITE: i32 = 7267;
const ALLOW_ENTER: &str = "VALAKAS_ALLOW_ENTER";

const HALL_OF_FLAMES: (i32, i32, i32) = (183_813, -115_157, -3_303);
const LAIR_ENTRY: (i32, i32, i32) = (204_328, -111_874, 70);
const LAIR_EXIT: (i32, i32, i32) = (150_037, -57_720, -2_976);

pub(crate) fn find_valakas(world: &World) -> Option<i32> {
    crate::game_loop::npc::bosses::grand_boss::find_spawned(world, VALAKAS)
}

pub(crate) fn klein_status_html(world: &World) -> &'static str {
    match world.valakas_entry_count {
        n if n < 50 => "31540-01.htm",
        n if n < 100 => "31540-02.htm",
        n if n < 150 => "31540-03.htm",
        n if n < MAX_PEOPLE => "31540-04.htm",
        _ => "31540-05.htm",
    }
}

pub(crate) fn enter_hall_of_flames(world: &mut World, player_oid: i32) -> Option<&'static str> {
    if inventory::count_of(world, player_oid, VACUALITE) < 1 {
        return Some("31540-06.htm");
    }
    teleport_player_rand(world, player_oid, HALL_OF_FLAMES, 0);
    helpers::set_player_var_int(world, player_oid, ALLOW_ENTER, 1);
    None
}

pub(crate) fn heart_enter(world: &mut World, player_oid: i32) -> Option<&'static str> {
    match crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) {
        Some(DORMANT | WAITING) => {}
        Some(FIGHTING) => return Some("31385-02.htm"),
        _ => return Some("31385-01.htm"),
    }
    if world.valakas_entry_count >= MAX_PEOPLE {
        return Some("31385-03.htm");
    }
    if helpers::player_var_int(world, player_oid, ALLOW_ENTER, 0) != 1 {
        return Some("31385-04.htm");
    }
    helpers::unset_player_var(world, player_oid, ALLOW_ENTER);
    teleport_player_rand(world, player_oid, LAIR_ENTRY, 600);
    world.valakas_entry_count += 1;

    // Only the first entry (`DORMANT`) starts the 30-minute window; later ones
    // must not re-arm it.
    if crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) == Some(DORMANT) {
        crate::game_loop::npc::bosses::grand_boss::set_status(world, VALAKAS, WAITING);
        schedule_beginning(world);
    }
    None
}

fn schedule_beginning(world: &mut World) {
    let wait_secs = world.cfg.grand_boss.valakas_wait_minutes.max(1).to_u64() * 60;
    world.scheduler.schedule(
        world.tick + wait_secs * TICKS_PER_SECOND,
        ScheduledTask::ValakasBeginning,
    );
}

pub(crate) fn on_spawned_from_record(
    world: &mut World,
    valakas_oid: i32,
    status: i32,
    fresh: bool,
) {
    if !fresh && status == FIGHTING {
        begin_fight_tasks(world, valakas_oid);
        return;
    }
    crate::game_loop::npc::set_invul(world, valakas_oid, true);
    // The entry count restarts after each death, or nobody gets in after 200
    // entries.
    if fresh {
        world.valakas_entry_count = 0;
    }
    if !fresh && status == WAITING {
        schedule_beginning(world);
    }
}

pub(crate) fn handle_beginning_timer(world: &mut World) {
    // A GM may have killed him during the window; only a still-`WAITING` boss
    // begins.
    if crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS) != Some(WAITING) {
        return;
    }
    let Some(oid) = find_valakas(world) else {
        return;
    };
    begin_cinematic(world, oid);
}

pub(crate) fn teleport_out(world: &mut World, player_oid: i32) {
    teleport_player_rand(world, player_oid, LAIR_EXIT, 500);
}

fn teleport_player_rand(world: &mut World, player_oid: i32, base: (i32, i32, i32), spread: i32) {
    let (dx, dy) = if spread > 0 {
        (world.roll(spread), world.roll(spread))
    } else {
        (0, 0)
    };
    crate::game_loop::death::teleport_player(world, player_oid, base.0 + dx, base.1 + dy, base.2);
}
