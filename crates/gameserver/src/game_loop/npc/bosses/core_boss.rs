//! Core's minions are script-spawned, not in the minion table: they respawn
//! after 60 s where they fell while Core lives.

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;

pub const CORE: i32 = 29006;
pub(crate) const CORE_DEFAULT_SPAWN: (i32, i32, i32) = (17726, 108_915, -6480);
const DEATH_KNIGHT: i32 = 29007;
const DOOM_WRAITH: i32 = 29008;
const SUSCEPTOR: i32 = 29011;

const MINION_SPAWNS: [(i32, i32, i32, i32); 19] = [
    (DEATH_KNIGHT, 17191, 109_298, -6488),
    (DEATH_KNIGHT, 17564, 109_548, -6488),
    (DEATH_KNIGHT, 17855, 109_552, -6488),
    (DEATH_KNIGHT, 18280, 109_202, -6488),
    (DEATH_KNIGHT, 18784, 109_253, -6488),
    (DEATH_KNIGHT, 18059, 108_314, -6488),
    (DEATH_KNIGHT, 17300, 108_444, -6488),
    (DEATH_KNIGHT, 17148, 110_071, -6648),
    (DEATH_KNIGHT, 18318, 110_077, -6648),
    (DEATH_KNIGHT, 17726, 110_391, -6648),
    (DOOM_WRAITH, 17113, 110_970, -6648),
    (DOOM_WRAITH, 17496, 110_880, -6648),
    (DOOM_WRAITH, 18061, 110_990, -6648),
    (DOOM_WRAITH, 18384, 110_698, -6648),
    (DOOM_WRAITH, 17993, 111_458, -6584),
    (SUSCEPTOR, 17297, 111_470, -6584),
    (SUSCEPTOR, 17893, 110_198, -6648),
    (SUSCEPTOR, 17706, 109_423, -6488),
    (SUSCEPTOR, 17849, 109_388, -6480),
];

pub(crate) const TELEPORT_CUBE: i32 = 899_099;
const CUBE_SPOTS: [(i32, i32, i32); 2] = [(16502, 110_165, -6394), (18948, 110_166, -6397)];
const CUBE_DESPAWN_MS: i64 = 900_000;
const CUBE_DESTINATIONS: [(i32, i32, i32); 2] = [(17719, 115_590, -6584), (17253, 114_232, -3440)];

const A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED: i32 = 1_000_001;
const INTRUDER_REMOVAL_SYSTEM_INITIATED: i32 = 1_000_002;
const REMOVING_INTRUDERS: i32 = 1_000_003;
const A_FATAL_ERROR_HAS_OCCURRED: i32 = 1_000_004;
const SYSTEM_IS_BEING_SHUT_DOWN: i32 = 1_000_005;
const EMPTY: i32 = 18_568;

const TAUNT_CHANCE: i32 = 100;

const MINION_RESPAWN_SECS: u64 = 60;
const DESPAWN_DELAY_SECS: u64 = 20;

pub(crate) fn on_core_spawned(world: &mut World, core_oid: i32) {
    world
        .objects
        .add_components(&core_oid, data::model::components::combat::Immobilized);
    // The flag is persisted, so a restart mid-fight does not replay the intro
    // lines.
    let first_attacked =
        crate::game_loop::upkeep::global_vars::get_bool(world, CORE_ATTACKED_VAR, false);
    world
        .objects
        .add_components(&core_oid, CoreState { first_attacked });
    for (npc_id, x, y, z) in MINION_SPAWNS {
        spawn_minion(world, npc_id, (x, y, z));
    }
}

pub(crate) const CORE_ATTACKED_VAR: &str = "Core_Attacked";

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct CoreState {
    pub first_attacked: bool,
}

pub(crate) fn on_core_attacked(world: &mut World, core_oid: i32) {
    let first = world
        .objects
        .get_component::<CoreState>(&core_oid)
        .is_some_and(|s| s.first_attacked);
    if first {
        if world.roll(TAUNT_CHANCE) == 0 {
            crate::game_loop::npc::say::npc_say_known(world, core_oid, REMOVING_INTRUDERS);
        }
        return;
    }
    if world
        .objects
        .get_component::<CoreState>(&core_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&core_oid, CoreState::default());
    }
    if let Some(s) = world.objects.get_component_mut::<CoreState>(&core_oid) {
        s.first_attacked = true;
    }
    crate::game_loop::upkeep::global_vars::set(world, CORE_ATTACKED_VAR, &true);
    crate::game_loop::npc::say::npc_say_known(
        world,
        core_oid,
        A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED,
    );
    crate::game_loop::npc::say::npc_say_known(world, core_oid, INTRUDER_REMOVAL_SYSTEM_INITIATED);
}

pub(crate) fn is_core_minion(npc_id: i32) -> bool {
    MINION_SPAWNS.iter().any(|(id, ..)| *id == npc_id)
}

/// Minions respawn only while Core is alive.
pub(crate) fn on_minion_killed(world: &mut World, minion_oid: i32, npc_id: i32) {
    if !core_is_alive(world) {
        return;
    }
    let Some((x, y, z)) = crate::game_loop::space::position::pos_of(world, minion_oid) else {
        return;
    };
    world.scheduler.schedule(
        world.tick + MINION_RESPAWN_SECS * TICKS_PER_SECOND,
        ScheduledTask::CoreMinionRespawn { npc_id, x, y, z },
    );
}

fn core_is_alive(world: &World) -> bool {
    use crate::game_loop::npc::bosses::grand_boss;
    grand_boss::status(world, CORE) == Some(grand_boss::ALIVE)
}

pub(crate) fn handle_minion_respawn(world: &mut World, npc_id: i32, (x, y, z): (i32, i32, i32)) {
    if !core_is_alive(world) {
        return;
    }
    spawn_minion(world, npc_id, (x, y, z));
}

fn spawn_minion(world: &mut World, npc_id: i32, (x, y, z): (i32, i32, i32)) {
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, 0) {
        world
            .objects
            .add_components(&oid, crate::game_loop::npc::minions::RaidMinion);
    }
}

pub(crate) fn on_core_killed(world: &mut World) {
    for (x, y, z) in CUBE_SPOTS {
        if let Some(cube) =
            crate::game_loop::npc::spawn::spawn_npc_at(world, TELEPORT_CUBE, x, y, z, 0)
        {
            world.scheduler.schedule(
                world.tick + data::model::ticks::ms_to_ticks(CUBE_DESPAWN_MS),
                ScheduledTask::DespawnNpc { npc_oid: cube },
            );
        }
    }
    crate::game_loop::upkeep::global_vars::set(world, CORE_ATTACKED_VAR, &false);
    let cores: Vec<i32> = world.npcs_with_id(CORE).to_vec();
    for oid in cores {
        if let Some(s) = world.objects.get_component_mut::<CoreState>(&oid) {
            s.first_attacked = false;
        }
    }
    world.scheduler.schedule(
        world.tick + DESPAWN_DELAY_SECS * TICKS_PER_SECOND,
        ScheduledTask::CoreDespawnMinions,
    );
}

pub(crate) fn handle_despawn_minions(world: &mut World) {
    let doomed: Vec<i32> = MINION_SPAWNS
        .iter()
        .flat_map(|(id, ..)| world.npcs_with_id(*id).iter().copied())
        .collect();
    crate::game_loop::npc::death::despawn_npcs(world, doomed);
}

pub(crate) fn say_death_lines(world: &mut World, core_oid: i32) {
    crate::game_loop::npc::say::npc_say_known(world, core_oid, A_FATAL_ERROR_HAS_OCCURRED);
    crate::game_loop::npc::say::npc_say_known(world, core_oid, SYSTEM_IS_BEING_SHUT_DOWN);
    crate::game_loop::npc::say::npc_say_known(world, core_oid, EMPTY);
}

/// The cube's teleport list is empty in the data, so the destinations are
/// supplied here.
pub(crate) fn cube_teleport(world: &mut World, player_oid: i32, button: Option<usize>) -> bool {
    let Some((x, y, z)) = button.and_then(|i| CUBE_DESTINATIONS.get(i).copied()) else {
        return false;
    };
    crate::game_loop::death::teleport_player(world, player_oid, x, y, z);
    true
}
