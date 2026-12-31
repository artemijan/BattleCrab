use super::*;

pub(crate) fn beats(world: &mut World, n: usize, mut beat: impl FnMut(&mut World)) {
    for _ in 0..n {
        beat(world);
    }
}

pub(crate) fn zone_sweeps(world: &mut World, n: usize, sweep: fn(&mut World)) {
    beats(world, n, |world| {
        world.tick += game_loop::space::effect_zones::SWEEP_PERIOD;
        sweep(world);
    });
}

pub(crate) fn armed_tasks(
    world: &World,
    test: impl Fn(&game_loop::scheduler::ScheduledTask) -> bool,
) -> usize {
    let queued = world.scheduler.pending_tasks_for_test();
    queued.iter().filter(|t| test(t)).count()
}

pub(crate) fn each_tick(world: &mut World, n: u64, mut run: impl FnMut(&mut World)) {
    for _ in 0..n {
        world.tick += 1;
        run(world);
    }
}

/// One tick at a time: a task scheduled by another task would never fire under
/// one big jump.
pub(crate) fn advance_ticks(world: &mut World, n: u64) {
    each_tick(world, n, apply_due_tasks);
}

/// Also runs movement, combat and the 1 s sweeps; [`advance_ticks`] only fires
/// timers.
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

pub(crate) fn pass_with_sweeps(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
        game_loop::npc::walkers::walker_tick(world);
        game_loop::quests::dispatch::handle_creature_see_sweep(world);
    }
}
