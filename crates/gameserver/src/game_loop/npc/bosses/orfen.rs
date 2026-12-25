//! Orfen (`ai/bosses/Orfen`) — the third grand-boss script.
//!
//! Two mechanics, both reactions to being attacked:
//!
//! - **The drag.** An attacker between 300 and 1000 units away has a 1-in-10
//!   chance per hit of being teleported *onto* Orfen and paralysed. This is the
//!   fight: Orfen punishes ranged damage specifically, and the band matters —
//!   melee (inside 300) is never dragged, and out past 1000 you are out of
//!   reach entirely.
//! - **The half-HP relocation.** The first time Orfen drops below half health
//!   it teleports to its nest (`POS[0]`); healed past 95 % she goes back out
//!   to one of the three roaming points (the 10 s `check_orfen_pos` beat).
//! - **Her guard.** Four Raikel Leos at ±100 around her, raid minions. A dead
//!   one comes back six minutes later where it fell while she lives; one
//!   strayed past 3000 is pulled back to her. They go 20 s after she dies.

use crate::game_loop::npc::cast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::world::World;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;

pub const ORFEN: i32 = 29014;
/// Riba Iren — the healer minion. Heals Orfen when **itself** wounded past
/// half, not when Orfen is.
pub const RIBA_IREN: i32 = 29018;

/// `PARALYSIS` (4064) — what the drag lands with.
const PARALYSIS: i32 = 4064;
/// `ORFEN_HEAL` (4516).
const ORFEN_HEAL: i32 = 4516;

/// `ORFEN_SPAWN_LOCATIONS`: `[0]` is the nest the half-HP relocation uses,
/// `[1..=3]` the roaming points she spawns at.
const SPAWN_POINTS: [(i32, i32, i32); 4] = [
    (43728, 17220, -4342),
    (55024, 17368, -5412),
    (53504, 21248, -5486),
    (53248, 24576, -5262),
];
const HOME: (i32, i32, i32) = SPAWN_POINTS[0];
/// Orfen's zone (`ZONE`, 12013).
const ZONE: i32 = 12013;
/// `ORFEN_RETURN_HP_FRACTION`.
const RETURN_HP_FRACTION: f64 = 0.95;
/// `RAIKEL_LEOS_NPC_ID`.
pub(crate) const RAIKEL_LEOS: i32 = 29016;
/// The four guards' offsets from Orfen at spawn.
const GUARD_OFFSETS: [(i32, i32); 4] = [(100, 100), (100, -100), (-100, 100), (-100, -100)];
/// `MINION_FOLLOW_RADIUS`.
const GUARD_LEASH: f64 = 3000.0;
/// `CHECK_POSITION_INTERVAL_MS` / `CHECK_MINION_INTERVAL_MS`: both 10 s from
/// spawn, so one beat runs both.
const CHECK_TICKS: u64 = 100;
/// `MINION_RESPAWN_DELAY_MS`.
const GUARD_RESPAWN_MS: i64 = 360_000;
/// `MINION_DESPAWN_DELAY_MS`.
const GUARD_DESPAWN_MS: i64 = 20_000;
/// `ORFEN_MESSAGES`: the drag says one of the first three, a seen skill any
/// of the four, each with the player's name.
const MESSAGES: [i32; 4] = [1_000_028, 1_000_029, 1_000_030, 1_000_031];
/// `SKILL_SEE_REACTION_CHANCE`.
const SKILL_SEE_CHANCE: i32 = 5;

/// One of Orfen's Raikel Leos (`MINIONS`).
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct OrfenGuard;

/// Where a fresh Orfen appears: 40 % the first roaming point, 30 % each of
/// the other two.
pub(crate) fn roll_spawn_point(world: &mut World) -> (i32, i32, i32) {
    match world.roll(10) {
        0..=3 => SPAWN_POINTS[1],
        4..=6 => SPAWN_POINTS[2],
        _ => SPAWN_POINTS[3],
    }
}

/// The drag band, from Java's `isInsideRadius2D(attacker, 1000) &&
/// !isInsideRadius2D(attacker, 300)`.
const DRAG_MIN: f64 = 300.0;
const DRAG_MAX: f64 = 1000.0;
/// `getRandom(10) == 0`.
const DRAG_CHANCE: i32 = 10;

/// Java `DISTANCE_CHECK`: dragged more than this from her spawn, Orfen resets.
const LEASH_RANGE: f64 = 10000.0;
/// The 5 s leash-check beat.
const DISTANCE_TICK_TICKS: u64 = 50;

/// Marks an Orfen that has already used its half-HP relocation, so it happens
/// once per life rather than on every hit below the threshold, and remembers her
/// spawn anchor for the leash check.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct OrfenState {
    pub teleported: bool,
    /// The spawn point the leash pulls her back to (Java `npc.getSpawn()`).
    pub home: (i32, i32, i32),
}

/// Java's `startQuestTimer("DISTANCE_CHECK", 5000, orfen, …, true)` at spawn:
/// remember where she started and begin the leash beat.
pub(crate) fn on_orfen_spawned(world: &mut World, orfen_oid: i32) {
    // Java `spawnBoss` places four Raikel Leos beside Orfen, raid minions; her
    // template has no `<minions>` of its own.
    let home = pos_of(world, orfen_oid).unwrap_or(HOME);
    for (dx, dy) in GUARD_OFFSETS {
        spawn_guard(world, (home.0 + dx, home.1 + dy, home.2));
    }
    world.scheduler.schedule(
        world.tick + CHECK_TICKS,
        ScheduledTask::OrfenCheck { orfen_oid },
    );
    world.objects.add_components(
        &orfen_oid,
        OrfenState {
            teleported: false,
            home,
        },
    );
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::OrfenDistanceCheck { orfen_oid },
    );
}

fn spawn_guard(world: &mut World, (x, y, z): (i32, i32, i32)) {
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, RAIKEL_LEOS, x, y, z, 0) {
        world.objects.add_components(
            &oid,
            (OrfenGuard, crate::game_loop::npc::minions::RaidMinion),
        );
    }
}

fn guards(world: &World) -> Vec<i32> {
    world
        .npcs_with_id(RAIKEL_LEOS)
        .iter()
        .copied()
        .filter(|oid| world.objects.has_component::<OrfenGuard>(oid))
        .collect()
}

/// `setSpawnPoint`: drop the aggro, make the point her new spawn, and
/// teleport there.
fn set_spawn_point(world: &mut World, orfen_oid: i32, index: usize) {
    let (x, y, z) = SPAWN_POINTS[index];
    crate::game_loop::ai::clear_aggro(world, orfen_oid);
    if let Some(s) = world.objects.get_component_mut::<OrfenState>(&orfen_oid) {
        s.home = (x, y, z);
    }
    crate::game_loop::npc::relocate_npc(world, orfen_oid, x, y, z, 0);
}

/// The 10 s `check_orfen_pos` and `check_minion_loc` beats.
pub(crate) fn handle_check(world: &mut World, orfen_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, orfen_oid)
        || !world.objects.has_component::<Vitals>(&orfen_oid)
    {
        return; // cancelled on death
    }
    let teleported = world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .is_some_and(|s| s.teleported);
    let healed = world
        .objects
        .get_component::<Vitals>(&orfen_oid)
        .is_some_and(|v| v.cur_hp > v.max_hp as f64 * RETURN_HP_FRACTION);
    let in_zone = super::common::in_boss_zone(world, ZONE, orfen_oid);
    if (teleported && healed) || (!in_zone && !teleported) {
        let index = world.roll(3) as usize + 1;
        set_spawn_point(world, orfen_oid, index);
        if let Some(s) = world.objects.get_component_mut::<OrfenState>(&orfen_oid) {
            s.teleported = false;
        }
    } else if teleported && !in_zone {
        set_spawn_point(world, orfen_oid, 0);
    }

    // A guard strayed past 3000 is put back beside her, and she drops her
    // aggro (Java clears the boss's list, not the minion's).
    for guard in guards(world) {
        let far = distance_2d(world, orfen_oid, guard).is_some_and(|d| d > GUARD_LEASH);
        if far && let Some((x, y, z)) = pos_of(world, orfen_oid) {
            crate::game_loop::npc::relocate_npc(world, guard, x, y, z, 0);
            crate::game_loop::ai::clear_aggro(world, orfen_oid);
        }
    }
    world.scheduler.schedule(
        world.tick + CHECK_TICKS,
        ScheduledTask::OrfenCheck { orfen_oid },
    );
}

/// `onKill(RAIKEL_LEOS)` while Orfen lives: another in six minutes, where
/// this one fell.
pub(crate) fn on_guard_killed(world: &mut World, guard_oid: i32) {
    if !world.objects.has_component::<OrfenGuard>(&guard_oid)
        || crate::game_loop::npc::bosses::grand_boss::status(world, ORFEN)
            != Some(crate::game_loop::npc::bosses::grand_boss::ALIVE)
    {
        return;
    }
    let Some((x, y, z)) = pos_of(world, guard_oid) else {
        return;
    };
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(GUARD_RESPAWN_MS),
        ScheduledTask::OrfenGuardRespawn { x, y, z },
    );
}

/// `spawn_minion`. Java's `cancelQuestTimers` on her death stops these; the
/// status check does the same here.
pub(crate) fn handle_guard_respawn(world: &mut World, at: (i32, i32, i32)) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ORFEN)
        != Some(crate::game_loop::npc::bosses::grand_boss::ALIVE)
    {
        return;
    }
    spawn_guard(world, at);
}

/// `onKill(ORFEN)`: the guards go 20 s later.
pub(crate) fn on_orfen_killed(world: &mut World) {
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(GUARD_DESPAWN_MS),
        ScheduledTask::OrfenDespawnGuards,
    );
}

pub(crate) fn handle_despawn_guards(world: &mut World) {
    for guard in guards(world) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, guard);
    }
}

/// `onSkillSee`: a skill with a positive effect point seen within 1000, one
/// time in five — Orfen names the caster, pulls them onto herself and
/// paralyses them. A summon's cast (`isSummon`) pulls the owner's first
/// servitor, else the pet (`getServitors().values().stream().findFirst()
/// .orElse(getPet())`), though the line still names the owner.
pub(crate) fn on_skill_seen(
    world: &mut World,
    orfen_oid: i32,
    caster_oid: i32,
    is_summon: bool,
    skill_id: i32,
    level: i32,
) {
    let pulled = if is_summon {
        match crate::game_loop::servitor::first_servitor(world, caster_oid)
            .or_else(|| crate::game_loop::servitor::pet_of(world, caster_oid))
        {
            Some(s) => s,
            None => return,
        }
    } else {
        caster_oid
    };
    let positive = world
        .data
        .skill_data
        .get(skill_id, level)
        .is_some_and(|s| s.effect_point > 0);
    if !positive || world.roll(SKILL_SEE_CHANCE) != 0 {
        return;
    }
    if !distance_2d(world, orfen_oid, pulled).is_some_and(|d| d <= DRAG_MAX) {
        return;
    }
    let line = MESSAGES[world.roll(4) as usize];
    if !is_summon {
        pull_and_paralyse(world, orfen_oid, caster_oid, line);
        return;
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, caster_oid);
    crate::game_loop::npc::say::npc_say_param(world, orfen_oid, line, Some(&name));
    // `originalCaster.teleToLocation(npc.getLocation())`: Orfen's spot and
    // heading.
    let Some(pos) = world.objects.get_component::<Position>(&orfen_oid).copied() else {
        return;
    };
    crate::game_loop::servitor::teleport_summon_to(
        world,
        pulled,
        (pos.x, pos.y, pos.z),
        pos.heading,
    );
    cast::cast_skill(world, orfen_oid, pulled, PARALYSIS, 1);
}

fn pull_and_paralyse(world: &mut World, orfen_oid: i32, player_oid: i32, line: i32) {
    let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
    crate::game_loop::npc::say::npc_say_param(world, orfen_oid, line, Some(&name));
    if !crate::game_loop::death::teleport_to_object(world, player_oid, orfen_oid) {
        return;
    }
    cast::cast_skill(world, orfen_oid, player_oid, PARALYSIS, 1);
}

/// Java `DISTANCE_CHECK`: dragged more than `LEASH_RANGE` from her spawn, Orfen
/// drops her hate and walks back — the anti-drag rule.
pub(crate) fn handle_distance_check(world: &mut World, orfen_oid: i32) {
    let home = world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .map(|s| s.home)
        .unwrap_or(HOME);
    if !crate::game_loop::npc::bosses::grand_boss::leash_to_home(
        world,
        orfen_oid,
        home,
        LEASH_RANGE,
    ) {
        return; // Java cancels the timer on death
    }
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::OrfenDistanceCheck { orfen_oid },
    );
}

/// `Orfen.onAttack`. Called after damage lands, with the damage that landed.
pub(crate) fn on_orfen_attacked(world: &mut World, orfen_oid: i32, attacker_oid: i32) {
    // The half-HP relocation wins when both could fire — Java's `if/else if`,
    // and the ordering matters: a boss that just relocated should not also drag
    // someone to where it no longer is.
    if try_half_hp_relocation(world, orfen_oid) {
        return;
    }
    try_drag(world, orfen_oid, attacker_oid);
}

/// `if (!_isTeleported && (hp - damage) < maxHp / 2)` — once per life.
fn try_half_hp_relocation(world: &mut World, orfen_oid: i32) -> bool {
    let already = world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .is_some_and(|s| s.teleported);
    if already {
        return false;
    }
    let below_half = world
        .objects
        .get_component::<Vitals>(&orfen_oid)
        .is_some_and(|v| v.cur_hp < v.max_hp as f64 / 2.0);
    if !below_half {
        return false;
    }
    if world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&orfen_oid, OrfenState::default());
    }
    if let Some(s) = world.objects.get_component_mut::<OrfenState>(&orfen_oid) {
        s.teleported = true;
    }
    // `setSpawnPoint(npc, 0)`: it disengages, the nest becomes its spawn, and
    // it teleports there.
    set_spawn_point(world, orfen_oid, 0);
    true
}

/// The drag: yank a mid-range attacker onto Orfen and paralyse them. Java's
/// `onAttack` gets the acting player, so a summon's blow drags its owner,
/// measured from the owner.
fn try_drag(world: &mut World, orfen_oid: i32, attacker_oid: i32) {
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    if world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_none()
    {
        return;
    }
    let Some(dist) = distance_2d(world, orfen_oid, player) else {
        return;
    };
    if !(DRAG_MIN..=DRAG_MAX).contains(&dist) {
        return;
    }
    if world.roll(DRAG_CHANCE) != 0 {
        return;
    }
    let line = MESSAGES[world.roll(3) as usize];
    pull_and_paralyse(world, orfen_oid, player, line);
}

/// Riba Iren heals Orfen when **the minion itself** drops below half — an
/// easy one to get backwards, since every other healer in the game reacts to
/// its master's health.
///
/// Java casts 4516 on the attacker (a heal on the player who hit it); what it
/// means is Orfen's heal, so it lands on Orfen. Java also skips it while the
/// minion is already casting.
pub(crate) fn on_riba_iren_attacked(world: &mut World, minion_oid: i32) {
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&minion_oid)
    {
        return;
    }
    let below_half = world
        .objects
        .get_component::<Vitals>(&minion_oid)
        .is_some_and(|v| v.cur_hp < v.max_hp as f64 / 2.0);
    if !below_half {
        return;
    }
    let Some(orfen_oid) = crate::game_loop::npc::bosses::grand_boss::find_alive(world, ORFEN)
    else {
        return;
    };
    cast::cast_skill(world, minion_oid, orfen_oid, ORFEN_HEAL, 1);
}

fn distance_2d(world: &World, a: i32, b: i32) -> Option<f64> {
    let pa = world.objects.get_component::<Position>(&a)?;
    let pb = world.objects.get_component::<Position>(&b)?;
    let (dx, dy) = ((pa.x - pb.x) as f64, (pa.y - pb.y) as f64);
    Some((dx * dx + dy * dy).sqrt())
}
