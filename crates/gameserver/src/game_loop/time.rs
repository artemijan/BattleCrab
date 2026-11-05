//! Shared time-unit constants for the 100 ms tick world — previously
//! re-declared file-locally by two dozen modules.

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
    world: &mut crate::world::World,
    delay_ms: i64,
    task: crate::scheduler::ScheduledTask,
) {
    let delay_ticks = (delay_ms.max(0) / 1000) as u64 * TICKS_PER_SECOND;
    world.scheduler.schedule(world.tick + delay_ticks, task);
}

/// `TimeUtil.getNextTime(hour, minute)` as a delay from `now` (UTC here,
/// the JVM's zone in Java): today's time, or tomorrow's once it has passed.
pub(crate) fn delay_to_next(now: i64, hour: i64, minute: i64) -> u64 {
    let mut at = now - now.rem_euclid(MILLIS_PER_DAY) + (hour * 3600 + minute * 60) * 1000;
    if at < now {
        at += MILLIS_PER_DAY;
    }
    (at - now).max(0) as u64
}

/// The next Monday 00:00 UTC at or after `now` (the weekly ranking managers'
/// `scheduleMondayReset` calendar).
/// 1970-01-01 was a Thursday, so Monday is epoch day 4 mod 7.
pub(crate) fn next_monday_utc(now: i64) -> i64 {
    let day = now.div_euclid(MILLIS_PER_DAY);
    let mut monday = day - (day - 4).rem_euclid(7);
    if monday * MILLIS_PER_DAY < now {
        monday += 7;
    }
    monday * MILLIS_PER_DAY
}
