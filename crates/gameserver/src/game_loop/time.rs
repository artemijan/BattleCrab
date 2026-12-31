use commons::number::ToNumber;

pub(crate) const TICKS_PER_SECOND: u64 = 10;
pub(crate) const MILLIS_PER_MINUTE: i64 = 60_000;
pub(crate) const MILLIS_PER_HOUR: i64 = 3_600_000;
pub(crate) const MILLIS_PER_DAY: i64 = 86_400_000;

/// Whole-second resolution; a past-due delay fires on the next timer sweep.
pub(crate) fn schedule_in_ms(
    world: &mut crate::game_loop::world::World,
    delay_ms: i64,
    task: crate::game_loop::scheduler::ScheduledTask,
) {
    let delay_ticks = (delay_ms / 1000).to_u64() * TICKS_PER_SECOND;
    world.scheduler.schedule(world.tick + delay_ticks, task);
}
