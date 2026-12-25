//! Core (`ai/bosses/Core`) — the second grand-boss script.
//!
//! Core's own mechanics are its **script-spawned minions**: they are not in the
//! NPC minion table, they respawn on a 60 s timer while Core lives (where the
//! fallen one lay), and they are cleared 20 s after it dies. Salvation's script
//! keeps its 19 spawn points in a list per type (`Map<Integer, List<Location>>`),
//! so all nineteen stand — ten Death Knights, five Doom Wraiths, four
//! Susceptors. On death Core also leaves two Teleportation Cubics (899099) for
//! a quarter of an hour.

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;

pub const CORE: i32 = 29006;
/// `CORE_DEFAULT_SPAWN`: where Core comes back after death.
pub(crate) const CORE_DEFAULT_SPAWN: (i32, i32, i32) = (17726, 108915, -6480);
const DEATH_KNIGHT: i32 = 29007;
const DOOM_WRAITH: i32 = 29008;
const SUSCEPTOR: i32 = 29011;

/// `MINION_SPAWN_POINTS`, all nineteen.
const MINION_SPAWNS: [(i32, i32, i32, i32); 19] = [
    (DEATH_KNIGHT, 17191, 109298, -6488),
    (DEATH_KNIGHT, 17564, 109548, -6488),
    (DEATH_KNIGHT, 17855, 109552, -6488),
    (DEATH_KNIGHT, 18280, 109202, -6488),
    (DEATH_KNIGHT, 18784, 109253, -6488),
    (DEATH_KNIGHT, 18059, 108314, -6488),
    (DEATH_KNIGHT, 17300, 108444, -6488),
    (DEATH_KNIGHT, 17148, 110071, -6648),
    (DEATH_KNIGHT, 18318, 110077, -6648),
    (DEATH_KNIGHT, 17726, 110391, -6648),
    (DOOM_WRAITH, 17113, 110970, -6648),
    (DOOM_WRAITH, 17496, 110880, -6648),
    (DOOM_WRAITH, 18061, 110990, -6648),
    (DOOM_WRAITH, 18384, 110698, -6648),
    (DOOM_WRAITH, 17993, 111458, -6584),
    (SUSCEPTOR, 17297, 111470, -6584),
    (SUSCEPTOR, 17893, 110198, -6648),
    (SUSCEPTOR, 17706, 109423, -6488),
    (SUSCEPTOR, 17849, 109388, -6480),
];

/// `TELEPORT_CUBE_NPC_ID`, and where `onKill` places the two of them.
pub(crate) const TELEPORT_CUBE: i32 = 899_099;
const CUBE_SPOTS: [(i32, i32, i32); 2] = [(16502, 110165, -6394), (18948, 110166, -6397)];
/// `TELEPORT_CUBE_DESPAWN_MS`.
const CUBE_DESPAWN_MS: i64 = 900_000;
/// The cube's two buttons (`899099.html`, `teleport OTHER 0/1`): the 3rd floor
/// of Cruma's core (`LOCATION_CRUMA_CORE_FLOOR3`) and the tower's entrance
/// (`LOCATION_CRUMA_ENTRANCE`).
const CUBE_DESTINATIONS: [(i32, i32, i32); 2] = [(17719, 115590, -6584), (17253, 114232, -3440)];

/// Core's lines (`NpcStringId`). The two intro lines fire **once**, on the
/// first hit of a life; `REMOVING_INTRUDERS` is a 1-in-100 taunt thereafter.
const A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED: i32 = 1_000_001;
const INTRUDER_REMOVAL_SYSTEM_INITIATED: i32 = 1_000_002;
const REMOVING_INTRUDERS: i32 = 1_000_003;
const A_FATAL_ERROR_HAS_OCCURRED: i32 = 1_000_004;
const SYSTEM_IS_BEING_SHUT_DOWN: i32 = 1_000_005;
/// `NpcStringId.EMPTY`, the third death line.
const EMPTY: i32 = 18_568;

/// `getRandom(100) == 0`.
const TAUNT_CHANCE: i32 = 100;

/// `startQuestTimer("spawn_minion", 60000, npc, null)`.
const MINION_RESPAWN_SECS: u64 = 60;
/// `startQuestTimer("despawn_minions", 20000, …)`.
const DESPAWN_DELAY_SECS: u64 = 20;

/// Core spawned: it is a stationary generator (Java `onSpawn` →
/// `setImmobilized(true)`), so it melees adjacent attackers but never chases —
/// then it places its minions.
pub(crate) fn on_core_spawned(world: &mut World, core_oid: i32) {
    world
        .objects
        .add_components(&core_oid, data::model::components::combat::Immobilized);
    // Java's spawn path restores `_firstAttacked` from `Core_Attacked`, so a
    // restart between the intro and the kill does not replay the intro lines.
    let first_attacked =
        crate::game_loop::upkeep::global_vars::get_bool(world, CORE_ATTACKED_VAR, false);
    world
        .objects
        .add_components(&core_oid, CoreState { first_attacked });
    for (npc_id, x, y, z) in MINION_SPAWNS {
        spawn_minion(world, npc_id, (x, y, z));
    }
}

/// Java's `_firstAttacked` — reset on death, so the intro plays once per life
/// rather than once per server run.
/// Java's `GlobalVariablesManager` key for `_firstAttacked` (`Core.onSave`).
pub(crate) const CORE_ATTACKED_VAR: &str = "Core_Attacked";

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct CoreState {
    pub first_attacked: bool,
}

/// `Core.onAttack` — the intro pair on the first hit, a rare taunt after.
pub(crate) fn on_core_attacked(world: &mut World, core_oid: i32) {
    let first = world
        .objects
        .get_component::<CoreState>(&core_oid)
        .is_some_and(|s| s.first_attacked);
    if first {
        // `if (getRandom(100) == 0)` — a rare line, not every swing.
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
    // Java `onSave()` persists `_firstAttacked` as `Core_Attacked`, so a
    // restart mid-fight does not replay the intro. Written on the transition
    // rather than on a save timer — same value, no lost-window.
    crate::game_loop::upkeep::global_vars::set(world, CORE_ATTACKED_VAR, true);
    // Both intro lines, in order.
    crate::game_loop::npc::say::npc_say_known(
        world,
        core_oid,
        A_NON_PERMITTED_TARGET_HAS_BEEN_DISCOVERED,
    );
    crate::game_loop::npc::say::npc_say_known(world, core_oid, INTRUDER_REMOVAL_SYSTEM_INITIATED);
}

/// Is this npc id one of Core's script-spawned minions?
pub(crate) fn is_core_minion(npc_id: i32) -> bool {
    MINION_SPAWNS.iter().any(|(id, ..)| *id == npc_id)
}

/// A Core minion died — respawn it in 60 s where it fell (Java keeps the
/// minion's own `getX/Y/Z` in `MinionRespawnData`), **but only while Core is
/// alive**. Java guards on `getStatus(CORE) == ALIVE`, so minions killed after
/// Core stop coming back rather than repopulating an empty lair.
pub(crate) fn on_minion_killed(world: &mut World, minion_oid: i32, npc_id: i32) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, CORE)
        != Some(crate::game_loop::npc::bosses::grand_boss::ALIVE)
    {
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

/// The 60 s timer firing.
pub(crate) fn handle_minion_respawn(world: &mut World, npc_id: i32, (x, y, z): (i32, i32, i32)) {
    // Core died while the timer ran: don't repopulate.
    if crate::game_loop::npc::bosses::grand_boss::status(world, CORE)
        != Some(crate::game_loop::npc::bosses::grand_boss::ALIVE)
    {
        return;
    }
    spawn_minion(world, npc_id, (x, y, z));
}

/// `spawnMinion`: a raid minion of Core's.
fn spawn_minion(world: &mut World, npc_id: i32, (x, y, z): (i32, i32, i32)) {
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, 0) {
        world
            .objects
            .add_components(&oid, crate::game_loop::npc::minions::RaidMinion);
    }
}

/// Core died: clear its minions after 20 s (Java's `despawn_minions` timer)
/// and set out the two exit cubes for 15 minutes.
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
    // `_firstAttacked = false` — the intro plays again next life.
    crate::game_loop::upkeep::global_vars::set(world, CORE_ATTACKED_VAR, false);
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

/// The despawn timer firing — remove every living Core minion.
pub(crate) fn handle_despawn_minions(world: &mut World) {
    let doomed: Vec<i32> = MINION_SPAWNS
        .iter()
        .flat_map(|(id, ..)| world.npcs_with_id(*id).iter().copied())
        .collect();
    for oid in doomed {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

/// Core's death lines, said before the minions are cleared.
pub(crate) fn say_death_lines(world: &mut World, core_oid: i32) {
    crate::game_loop::npc::say::npc_say_known(world, core_oid, A_FATAL_ERROR_HAS_OCCURRED);
    crate::game_loop::npc::say::npc_say_known(world, core_oid, SYSTEM_IS_BEING_SHUT_DOWN);
    crate::game_loop::npc::say::npc_say_known(world, core_oid, EMPTY);
}

/// The cube's `teleport OTHER <n>` button. Java's cube is a `Teleporter` with
/// no teleport list, so both buttons only log a warning there and nobody
/// leaves; the script's own `TELEPORT floor3/ground` handler, which nothing
/// calls, shows where they were meant to go. The port sends them there.
pub(crate) fn cube_teleport(world: &mut World, player_oid: i32, button: Option<usize>) -> bool {
    let Some((x, y, z)) = button.and_then(|i| CUBE_DESTINATIONS.get(i).copied()) else {
        return false;
    };
    crate::game_loop::death::teleport_player(world, player_oid, x, y, z);
    true
}
