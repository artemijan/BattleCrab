use crate::game_loop::npc::cast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::world::World;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;

pub const ORFEN: i32 = 29014;
/// Heals Orfen when the minion itself is wounded past half, not when Orfen is.
pub const RIBA_IREN: i32 = 29018;

const PARALYSIS: i32 = 4064;
const ORFEN_HEAL: i32 = 4516;

const SPAWN_POINTS: [(i32, i32, i32); 4] = [
    (43728, 17220, -4342),
    (55024, 17368, -5412),
    (53504, 21248, -5486),
    (53248, 24576, -5262),
];
const HOME: (i32, i32, i32) = SPAWN_POINTS[0];
const ZONE: i32 = 12013;
const RETURN_HP_FRACTION: f64 = 0.95;
pub(crate) const RAIKEL_LEOS: i32 = 29016;
const GUARD_OFFSETS: [(i32, i32); 4] = [(100, 100), (100, -100), (-100, 100), (-100, -100)];
const GUARD_LEASH: f64 = 3000.0;
/// Both checks run every 10 s from spawn, so one beat does both.
const CHECK_TICKS: u64 = 100;
const GUARD_RESPAWN_MS: i64 = 360_000;
const GUARD_DESPAWN_MS: i64 = 20_000;
const MESSAGES: [i32; 4] = [1_000_028, 1_000_029, 1_000_030, 1_000_031];
const SKILL_SEE_CHANCE: i32 = 5;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct OrfenGuard;

pub(crate) fn roll_spawn_point(world: &mut World) -> (i32, i32, i32) {
    match world.roll(10) {
        0..=3 => SPAWN_POINTS[1],
        4..=6 => SPAWN_POINTS[2],
        _ => SPAWN_POINTS[3],
    }
}

const DRAG_MIN: f64 = 300.0;
const DRAG_MAX: f64 = 1000.0;
const DRAG_CHANCE: i32 = 10;

const LEASH_RANGE: f64 = 10000.0;
const DISTANCE_TICK_TICKS: u64 = 50;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct OrfenState {
    pub teleported: bool,
    pub home: (i32, i32, i32),
}

pub(crate) fn on_orfen_spawned(world: &mut World, orfen_oid: i32) {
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

fn set_spawn_point(world: &mut World, orfen_oid: i32, index: usize) {
    let (x, y, z) = SPAWN_POINTS[index];
    crate::game_loop::ai::clear_aggro(world, orfen_oid);
    if let Some(s) = world.objects.get_component_mut::<OrfenState>(&orfen_oid) {
        s.home = (x, y, z);
    }
    crate::game_loop::npc::relocate_npc(world, orfen_oid, x, y, z, 0);
}

pub(crate) fn handle_check(world: &mut World, orfen_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, orfen_oid)
        || !world.objects.has_component::<Vitals>(&orfen_oid)
    {
        return;
    }
    let teleported = world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .is_some_and(|s| s.teleported);
    let healed = world
        .objects
        .get_component::<Vitals>(&orfen_oid)
        .is_some_and(|v| v.cur_hp > f64::from(v.max_hp) * RETURN_HP_FRACTION);
    let in_zone = super::common::in_boss_zone(world, ZONE, orfen_oid);
    if (teleported && healed) || (!in_zone && !teleported) {
        let index = world.roll_index(3) + 1;
        set_spawn_point(world, orfen_oid, index);
        if let Some(s) = world.objects.get_component_mut::<OrfenState>(&orfen_oid) {
            s.teleported = false;
        }
    } else if teleported && !in_zone {
        set_spawn_point(world, orfen_oid, 0);
    }

    // Orfen's aggro is cleared, not the guard's.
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

pub(crate) fn handle_guard_respawn(world: &mut World, at: (i32, i32, i32)) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ORFEN)
        != Some(crate::game_loop::npc::bosses::grand_boss::ALIVE)
    {
        return;
    }
    spawn_guard(world, at);
}

pub(crate) fn on_orfen_killed(world: &mut World) {
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(GUARD_DESPAWN_MS),
        ScheduledTask::OrfenDespawnGuards,
    );
}

pub(crate) fn handle_despawn_guards(world: &mut World) {
    let guards = guards(world);
    crate::game_loop::npc::death::despawn_npcs(world, guards);
}

/// A summon's cast pulls the owner's first servitor, else the pet, though the
/// line names the owner.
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
    let line = *world.pick(&MESSAGES);
    if !is_summon {
        pull_and_paralyse(world, orfen_oid, caster_oid, line);
        return;
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, caster_oid);
    crate::game_loop::npc::say::npc_say_param(world, orfen_oid, line, Some(&name));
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

pub(crate) fn handle_distance_check(world: &mut World, orfen_oid: i32) {
    let home = world
        .objects
        .get_component::<OrfenState>(&orfen_oid)
        .map_or(HOME, |s| s.home);
    if !crate::game_loop::npc::bosses::grand_boss::leash_to_home(
        world,
        orfen_oid,
        home,
        LEASH_RANGE,
    ) {
        return;
    }
    world.scheduler.schedule(
        world.tick + DISTANCE_TICK_TICKS,
        ScheduledTask::OrfenDistanceCheck { orfen_oid },
    );
}

pub(crate) fn on_orfen_attacked(world: &mut World, orfen_oid: i32, attacker_oid: i32) {
    // The half-HP relocation wins over the drag when both could fire.
    if try_half_hp_relocation(world, orfen_oid) {
        return;
    }
    try_drag(world, orfen_oid, attacker_oid);
}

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
        .is_some_and(|v| v.cur_hp < f64::from(v.max_hp) / 2.0);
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
    set_spawn_point(world, orfen_oid, 0);
    true
}

/// A summon's blow drags its owner, measured from the owner.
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
    let line = MESSAGES[world.roll_index(3)];
    pull_and_paralyse(world, orfen_oid, player, line);
}

/// Heals when the minion itself is below half; the heal lands on Orfen, not on
/// the attacker.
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
        .is_some_and(|v| v.cur_hp < f64::from(v.max_hp) / 2.0);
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
    let (dx, dy) = (f64::from(pa.x - pb.x), f64::from(pa.y - pb.y));
    Some((dx * dx + dy * dy).sqrt())
}
