//! Shared time-unit constants for the 100 ms tick world — previously
//! re-declared file-locally by two dozen modules.

use commons::unsigned::ToUnsigned;

/// Game-loop ticks per second (the loop runs at [`super::TICK`], 100 ms).
pub(crate) const TICKS_PER_SECOND: u64 = 10;
pub(crate) const MILLIS_PER_MINUTE: i64 = 60_000;
pub(crate) const MILLIS_PER_HOUR: i64 = 3_600_000;
pub(crate) const MILLIS_PER_DAY: i64 = 86_400_000;

/// Schedule `task` to fire `delay_ms` from now at whole-second resolution —
/// the arming idiom the wall-clock schedulers (siege, manor,
/// punishments, auctions, events, cursed weapons) each hand-rolled. A
/// past-due delay fires on the next timer sweep.
pub(crate) fn schedule_in_ms(
    world: &mut crate::game_loop::world::World,
    delay_ms: i64,
    task: crate::game_loop::scheduler::ScheduledTask,
) {
    let delay_ticks = (delay_ms / 1000).to_u64() * TICKS_PER_SECOND;
    world.scheduler.schedule(world.tick + delay_ticks, task);
}
