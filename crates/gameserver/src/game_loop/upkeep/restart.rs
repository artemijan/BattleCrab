//! Scheduled restart — Java's `ServerRestartManager`.
//!
//! At boot it works out the restart moment from `ServerRestartSchedule` and
//! `ServerRestartDays`, and starts a `ServerRestartScheduleCountdown`-second
//! restart (`Shutdown.startShutdown`) that long before it. It schedules once
//! and never again: an aborted scheduled restart stays aborted until the next
//! boot.
//!
//! Kept from Java:
//! - One calendar is reused for every entry. Each entry sets the hour and
//!   minute on the date the previous entry left, so an entry can be pushed a
//!   day later than its own time needs.
//! - The time shown at login ("Next restart is scheduled at ...") is that
//!   calendar after the last entry, not the entry that won.
//! - The calendar is lenient: "25:00" is 01:00 the next day.
//! - Any bad entry ("8", "x:00") drops the whole schedule with "The
//!   scheduled server restart config is not set properly, please correct
//!   it!".
//! - Seconds are zeroed but the milliseconds of now are kept.
//!
//! Where Java differs:
//! - The times are UTC (the port keeps no time zone).
//! - A day list naming no weekday loops for ever in Java. Here it counts as
//!   a bad schedule.
//!
//! **Java's `DeadLockDetector` is deliberately not ported**, and the reason is
//! structural rather than a deferral. It calls
//! `ThreadMXBean.findDeadlockedThreads()`, which reports cycles in monitor
//! ownership — a real hazard in Mobius, where game state is shared across a
//! thread pool behind `synchronized`. This port owns all mutable game state on
//! the single game thread and has **exactly one lock in the whole gameserver**
//! (`geo::GeoEngine::nswe_overrides`), acquired only as a leaf: every call site
//! takes it, reads or inserts, and drops it without calling out. A deadlock
//! needs either two locks ordered differently or a re-entrant acquisition, and
//! neither is expressible here. Porting the detector would add a thread to
//! search for a condition the architecture excludes.
//!
//! `DeadLockDetector`/`DeadLockCheckInterval`/`RestartOnDeadlock` are therefore
//! parsed and unread, which `config/server.rs` records at the fields. Re-check
//! the lock count before concluding this is still true.
//!
//! **A stall watchdog is also not being ported**, and that is a settled
//! decision rather than an open item. The tempting substitute — a thread
//! watching a heartbeat the game loop bumps each tick, restarting when it stops
//! advancing — was written and then removed on purpose. It detects a *different*
//! condition from the one the config keys name (a wedged loop, not a lock
//! cycle), so shipping it behind `DeadLockDetector` would make an operator who
//! enables that key believe they have Java's guarantee when they do not. This
//! codebase's most-repeated failure is exactly that gap between a flag being on
//! and the behaviour matching. If a stall watchdog is ever wanted it belongs
//! under its own config key, as its own feature, argued on its own merits — not
//! as a stand-in for a detector whose condition cannot arise here.

use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
use tracing::info;

use crate::scheduler::ScheduledTask;
use crate::scheduler::ms_to_ticks;
use crate::world::World;

/// The constructor's loop: `(lastDelay, lastRestart)`, the delay to the
/// soonest entry and the calendar's final value. `None` on any bad entry.
pub(crate) fn plan_restart(now: i64, schedule: &[String], days: &[i32]) -> Option<(i64, i64)> {
    let mut cal = now;
    let mut last_delay = 0;
    for entry in schedule {
        let split = commons::util::java_split(entry.trim(), ":");
        let h: i64 = split.first()?.parse::<i32>().ok()?.into();
        let m: i64 = split.get(1)?.parse::<i32>().ok()?.into();
        // `set(HOUR_OF_DAY, h)`, `set(MINUTE, m)`, `set(SECOND, 0)`.
        cal = cal - cal.rem_euclid(MILLIS_PER_DAY)
            + h * MILLIS_PER_HOUR
            + m * MILLIS_PER_MINUTE
            + cal.rem_euclid(1000);
        if cal < now {
            cal += MILLIS_PER_DAY;
        }
        if !days.is_empty() {
            let mut hops = 0;
            while !days.contains(&calendar_day_of_week(cal)) {
                if hops == 7 {
                    return None;
                }
                cal += MILLIS_PER_DAY;
                hops += 1;
            }
        }
        let delay = cal - now;
        if last_delay == 0 || delay < last_delay {
            last_delay = delay;
        }
    }
    if schedule.is_empty() {
        return None;
    }
    Some((last_delay, cal))
}

/// `Calendar.DAY_OF_WEEK` for an epoch-millis instant: Sunday = 1 … Saturday
/// = 7.
pub(crate) fn calendar_day_of_week(millis: i64) -> i32 {
    let days = millis.div_euclid(MILLIS_PER_DAY);
    ((days + 4).rem_euclid(7) + 1) as i32
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `nextRestartTime`: `HH:mm` with no day list or all seven, otherwise
/// `MMMM d'st' HH:mm` (`Locale.UK`).
pub(crate) fn format_next_restart(at: i64, day_count: usize) -> String {
    let hm = format!(
        "{:02}:{:02}",
        at.rem_euclid(MILLIS_PER_DAY) / MILLIS_PER_HOUR,
        at.rem_euclid(MILLIS_PER_HOUR) / MILLIS_PER_MINUTE
    );
    if day_count == 0 || day_count == 7 {
        return hm;
    }
    let (_, month, day) = commons::util::civil_from_days(at.div_euclid(MILLIS_PER_DAY));
    let suffix = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    format!("{} {day}{suffix} {hm}", MONTHS[(month - 1) as usize])
}

/// `ServerRestartManager`'s constructor (built at boot when
/// `ServerRestartScheduleEnabled`).
pub(crate) fn schedule_server_restart(world: &mut World) {
    let cfg = &world.cfg.server;
    if !cfg.server_restart_schedule_enabled {
        return;
    }
    let now = commons::util::now_millis();
    let Some((delay, at)) =
        plan_restart(now, &cfg.server_restart_schedule, &cfg.server_restart_days)
    else {
        info!("The scheduled server restart config is not set properly, please correct it!");
        return;
    };
    let shown = format_next_restart(at, cfg.server_restart_days.len());
    // `ThreadPool.schedule` runs a negative delay at once.
    let fire_in = (delay - i64::from(cfg.server_restart_schedule_countdown) * 1000).max(0);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(fire_in),
        ScheduledTask::ServerRestartSchedule,
    );
    info!("Scheduled server restart at {shown} (UTC).");
    world.shutdown.next_restart_time = Some(shown);
}

/// `ServerRestartTask`.
pub(crate) fn handle_server_restart_schedule(world: &mut World) {
    let countdown = world.cfg.server.server_restart_schedule_countdown;
    super::shutdown::start(world, None, countdown, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// 1970-01-01 was a Thursday, which `Calendar.DAY_OF_WEEK` numbers 5.
    #[test]
    fn day_of_week_matches_javas_calendar_numbering() {
        assert_eq!(calendar_day_of_week(0), 5); // Thu
        assert_eq!(calendar_day_of_week(3 * MILLIS_PER_DAY), 1); // Sun
        assert_eq!(calendar_day_of_week(4 * MILLIS_PER_DAY), 2); // Mon
        assert_eq!(calendar_day_of_week(9 * MILLIS_PER_DAY), 7); // Sat
    }

    /// The soonest entry wins the delay; the shown time is where the shared
    /// calendar ended, and the milliseconds of now are kept.
    #[test]
    fn the_soonest_wins_and_the_last_calendar_is_shown() {
        let now = 7 * MILLIS_PER_HOUR + 250; // Thu 07:00:00.250
        let (delay, at) = plan_restart(now, &sched(&["08:00", "06:00"]), &[]).unwrap();
        assert_eq!(delay, MILLIS_PER_HOUR);
        assert_eq!(at, MILLIS_PER_DAY + 6 * MILLIS_PER_HOUR + 250);
        assert_eq!(format_next_restart(at, 0), "06:00");
    }

    /// The calendar carries over: after "06:00" rolled to tomorrow, "08:00"
    /// is set on tomorrow too, and today's 08:00 is never tried.
    #[test]
    fn a_later_entry_inherits_the_rolled_date() {
        let now = 7 * MILLIS_PER_HOUR;
        let (delay, _) = plan_restart(now, &sched(&["06:00", "08:00"]), &[]).unwrap();
        assert_eq!(delay, 23 * MILLIS_PER_HOUR);
    }

    /// Lenient fields, and any bad entry drops the whole schedule.
    #[test]
    fn lenient_hours_and_bad_entries() {
        let (delay, _) = plan_restart(0, &sched(&["25:00"]), &[]).unwrap();
        assert_eq!(delay, 25 * MILLIS_PER_HOUR);
        assert!(plan_restart(0, &sched(&["08:00", "8"]), &[]).is_none());
        assert!(plan_restart(0, &sched(&["x:00"]), &[]).is_none());
        assert!(plan_restart(0, &sched(&[""]), &[]).is_none());
        assert!(plan_restart(0, &sched(&["08:00"]), &[99]).is_none());
    }

    /// With a day list the slot skips to a permitted weekday and shows the
    /// date: from Thursday 1970-01-01 06:00, Monday is the 5th.
    #[test]
    fn restart_days_skip_and_show_the_date() {
        let (delay, at) = plan_restart(6 * MILLIS_PER_HOUR, &sched(&["08:00"]), &[2]).unwrap();
        assert_eq!(delay, 4 * MILLIS_PER_DAY + 2 * MILLIS_PER_HOUR);
        assert_eq!(format_next_restart(at, 1), "January 5th 08:00");
        assert_eq!(format_next_restart(0, 1), "January 1st 00:00");
        assert_eq!(format_next_restart(22 * MILLIS_PER_DAY, 7), "00:00");
    }
}
