//! Letting the world run. The three differ: read before choosing.

use super::*;

/// Does `beat` to the world `n` times over.
pub(crate) fn beats(world: &mut World, n: usize, mut beat: impl FnMut(&mut World)) {
    for _ in 0..n {
        beat(world);
    }
}

/// Run one of the zone sweeps (`space::effect_zones`) `n` times at its period.
pub(crate) fn zone_sweeps(world: &mut World, n: usize, sweep: fn(&mut World)) {
    beats(world, n, |world| {
        world.tick += game_loop::space::effect_zones::SWEEP_PERIOD;
        sweep(world);
    });
}

/// How many queued timers pass `test`.
pub(crate) fn armed_tasks(
    world: &World,
    test: impl Fn(&game_loop::scheduler::ScheduledTask) -> bool,
) -> usize {
    let queued = world.scheduler.pending_tasks_for_test();
    queued.iter().filter(|t| test(t)).count()
}

/// Each of the next `n` ticks, `run` once.
pub(crate) fn each_tick(world: &mut World, n: u64, mut run: impl FnMut(&mut World)) {
    for _ in 0..n {
        world.tick += 1;
        run(world);
    }
}

/// Advance the world one tick at a time, firing due tasks each tick like
/// the real loop — a task scheduled by another task (launch → finish)
/// would never fire under a single big jump + one drain.
pub(crate) fn advance_ticks(world: &mut World, n: u64) {
    each_tick(world, n, apply_due_tasks);
}

/// Run the real per-tick systems (movement + player combat + the 1 s AI /
/// stance sweeps) alongside the scheduler, like `game_loop::run` does —
/// `advance_ticks` only fires timers.
pub(crate) fn advance_world(world: &mut World, n: u64) {
    each_tick(world, n, |world| {
        apply_due_tasks(world);
        visibility::movement_tick(world);
        combat::player_combat_tick(world);
        if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
            ai::npc_ai_tick(world);
            combat::stance_tick(world);
        }
    });
}

pub(crate) fn pass(world: &mut World, seconds: u64) {
    advance_world(world, seconds * 10);
}

pub(crate) fn advance_moving(world: &mut World, n: u64) {
    each_tick(world, n, |world| {
        apply_due_tasks(world);
        if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
            ai::npc_ai_tick(world);
        }
        visibility::movement_tick(world);
    });
}

pub(crate) fn seconds(world: &mut World, s: u64) {
    advance_ticks(world, data::model::ticks::ms_to_ticks(s * 1000));
}

/// `n` seconds with the sweeps the server runs: sight and routes.
pub(crate) fn pass_with_sweeps(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
        game_loop::npc::walkers::walker_tick(world);
        game_loop::quests::dispatch::handle_creature_see_sweep(world);
    }
}
