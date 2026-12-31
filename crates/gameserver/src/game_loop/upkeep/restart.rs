//! Scheduled restart — Java's `ServerRestartManager`.
//!
//! Writes into the same place as `//server_restart`: `pending_shutdown` plus a
//! `ServerShutdownTick`, so a scheduled restart and a GM one share one
//! countdown and one abort (`//server_abort`).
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
use commons::unsigned::ToUnsigned;
use tracing::info;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;

/// `ServerRestartManager`'s constructor: of every `HH:MM` in
/// `ServerRestartSchedule`, pick the **soonest** future occurrence — skipping
/// forward to a permitted weekday when `ServerRestartDays` is non-empty — and
/// return how many milliseconds away it is.
///
/// Java's day numbering is `Calendar.DAY_OF_WEEK`: Sunday = 1 … Saturday = 7.
/// `now_millis` is epoch-based and 1970-01-01 was a **Thursday**, so the
/// weekday is `((days + 4) % 7) + 1`.
///
/// J, fixed: Java reuses one `Calendar` for every entry, so an entry rolled to
/// tomorrow (or to a permitted weekday) leaves the next entry starting from
/// that later date, and `lastRestart` aliases the same object, so the time
/// it names is the last entry's, not the soonest. Each entry starts from now
/// here.
///
/// Returns `None` when the schedule is empty or every entry is unparseable —
/// Java logs "the scheduled server restart config is not set properly" and
/// schedules nothing.
pub(crate) fn next_restart_delay_ms(
    now_millis: i64,
    schedule: &[String],
    days: &[i32],
) -> Option<i64> {
    let day_start = now_millis - now_millis.rem_euclid(MILLIS_PER_DAY);
    let mut best: Option<i64> = None;
    for entry in schedule {
        let mut parts = entry.trim().split(':');
        let (Some(h), Some(m)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(h), Ok(m)) = (h.trim().parse::<i64>(), m.trim().parse::<i64>()) else {
            continue;
        };
        if !(0..24).contains(&h) || !(0..60).contains(&m) {
            continue;
        }
        let mut at = day_start + h * MILLIS_PER_HOUR + m * MILLIS_PER_MINUTE;
        // `if (restartTime < currentTime) add(DAY_OF_WEEK, 1)` — today's slot
        // has passed, so take tomorrow's.
        if at < now_millis {
            at += MILLIS_PER_DAY;
        }
        if !days.is_empty() {
            // `while (!SERVER_RESTART_DAYS.contains(day)) add(DAY_OF_WEEK, 1)`.
            // Bounded at 7 hops: an unmatchable day list would spin forever in
            // Java, and there are only seven to try.
            let mut hops = 0;
            while !days.contains(&calendar_day_of_week(at)) && hops < 7 {
                at += MILLIS_PER_DAY;
                hops += 1;
            }
            if !days.contains(&calendar_day_of_week(at)) {
                continue; // no permitted day — this entry can never fire
            }
        }
        let delay = at - now_millis;
        if best.is_none_or(|b| delay < b) {
            best = Some(delay);
        }
    }
    best
}

/// `ServerRestartManager.getNextRestartTime`: the soonest scheduled restart
/// as `HH:mm`, or — when `ServerRestartDays` names only some weekdays —
/// `MMMM d'th' HH:mm` (`Locale.UK`, e.g. "December 24th 06:00"); "unknown"
/// when the schedule names no valid time.
pub(crate) fn next_restart_time_text(now_millis: i64, schedule: &[String], days: &[i32]) -> String {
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
    let Some(delay) = next_restart_delay_ms(now_millis, schedule, days) else {
        return "unknown".to_string();
    };
    let (_, month, day, hour, minute, _) = commons::util::civil_from_millis(now_millis + delay);
    if days.is_empty() || days.len() == 7 {
        return format!("{hour:02}:{minute:02}");
    }
    let suffix = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    let month_name = MONTHS[month.to_usize().saturating_sub(1).min(11)];
    format!("{month_name} {day}{suffix} {hour:02}:{minute:02}")
}

/// `EnterWorld`, after the announcements: with `ServerRestartScheduleEnabled`
/// and `ServerRestartScheduleMessage`, a `[SERVER]` line naming the next
/// scheduled restart.
pub(crate) fn send_login_notice(world: &World, client_id: u32) {
    let cfg = &world.cfg.server;
    if !cfg.server_restart_schedule_enabled || !cfg.server_restart_schedule_message {
        return;
    }
    let when = next_restart_time_text(
        commons::util::now_millis(),
        &cfg.server_restart_schedule,
        &cfg.server_restart_days,
    );
    let say = network::server_packets::creature_say(
        0,
        data::enums::ChatType::Battlefield,
        "[SERVER]",
        &format!("Next restart is scheduled at {when}."),
        None,
    );
    crate::game_loop::helpers::send_to_client(world, client_id, say.clone());
    if let Some(oid) = world.player_oid(client_id) {
        crate::game_loop::social::chat::snoop::mirror_say(world, oid, &say);
    }
}

/// `Calendar.DAY_OF_WEEK` for an epoch-millis instant: Sunday = 1 … Saturday
/// = 7.
fn calendar_day_of_week(millis: i64) -> i32 {
    let days = millis.div_euclid(MILLIS_PER_DAY);
    ((days + 4).rem_euclid(7) + 1) as i32
}

/// Arm the scheduled restart at boot (Java builds `ServerRestartManager` when
/// `ServerRestartScheduleEnabled`).
///
/// Java schedules the *task* `countdown` seconds before the restart moment and
/// the task then runs a `countdown`-second shutdown, so the server actually
/// goes down at the configured time rather than `countdown` past it. The same
/// arithmetic is kept here, including the case where the countdown is longer
/// than the delay: Java would schedule at a negative delay (firing at once),
/// which `saturating_sub` reproduces as "fire on the next tick".
pub(crate) fn schedule_server_restart(world: &mut World) {
    let cfg = &world.cfg.server;
    if !cfg.server_restart_schedule_enabled {
        return;
    }
    let now = commons::util::now_millis();
    let Some(delay_ms) =
        next_restart_delay_ms(now, &cfg.server_restart_schedule, &cfg.server_restart_days)
    else {
        info!(
            "ServerRestartManager: the scheduled server restart config is not set properly, please correct it!"
        );
        return;
    };
    let countdown_ms = i64::from(cfg.server_restart_schedule_countdown) * 1000;
    let fire_in_ms = (delay_ms - countdown_ms).max(0);
    let at = world.tick + ms_to_ticks(fire_in_ms);
    world
        .scheduler
        .schedule(at, ScheduledTask::ServerRestartSchedule);
    info!(
        "ServerRestartManager: scheduled server restart in {} minutes.",
        delay_ms / MILLIS_PER_MINUTE
    );
}

/// The scheduled moment arrived: start the countdown, then re-arm for the next
/// slot so the schedule repeats (Java re-creates the manager on restart; here
/// the process may outlive an aborted countdown, so re-arming keeps the
/// schedule alive either way).
pub(crate) fn handle_server_restart_schedule(world: &mut World) {
    let countdown = world.cfg.server.server_restart_schedule_countdown;
    crate::game_loop::admin::begin_shutdown(world, countdown, true);
    schedule_server_restart(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1970-01-01 was a Thursday, which `Calendar.DAY_OF_WEEK` numbers 5.
    #[test]
    fn day_of_week_matches_javas_calendar_numbering() {
        assert_eq!(calendar_day_of_week(0), 5); // Thu
        assert_eq!(calendar_day_of_week(3 * MILLIS_PER_DAY), 1); // Sun
        assert_eq!(calendar_day_of_week(4 * MILLIS_PER_DAY), 2); // Mon
        assert_eq!(calendar_day_of_week(9 * MILLIS_PER_DAY), 7); // Sat
    }

    /// The **soonest** entry wins, not the first one listed; a time already past
    /// today rolls to tomorrow rather than reading as "overdue" (Java's
    /// `add(DAY_OF_WEEK, 1)`); `ServerRestartDays` skips forward to a permitted
    /// weekday. An empty or malformed schedule, or days that no weekday
    /// satisfies, arm nothing, which is Java's "config is not set properly" path
    /// rather than a restart at midnight.
    #[test]
    fn the_next_restart_is_the_soonest_permitted_slot() {
        const MONDAY: i32 = 2;
        const H: i64 = MILLIS_PER_HOUR;
        // `now` is hours into Thursday 1970-01-01.
        let cases: [(i64, &[&str], &[i32], Option<i64>); 7] = [
            (6, &["23:00", "08:00", "12:00"], &[], Some(2 * H)),
            (20, &["08:00"], &[], Some(12 * H)),
            (6, &["08:00"], &[MONDAY], Some(4 * MILLIS_PER_DAY + 2 * H)),
            (0, &[], &[], None),
            (0, &["nonsense"], &[], None),
            (0, &["25:00"], &[], None),
            (0, &["08:00"], &[99], None),
        ];
        for (hour, times, days, want) in cases {
            let schedule: Vec<String> =
                times.iter().map(std::string::ToString::to_string).collect();
            assert_eq!(
                next_restart_delay_ms(hour * H, &schedule, days),
                want,
                "at {hour}:00, {times:?} on {days:?}"
            );
        }
    }
}
