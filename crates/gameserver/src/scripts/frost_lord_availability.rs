//! `ai/areas/FrostCastleZone/FrostLordAvailability`: the `AvailableFrostLord`
//! global variable is set true on Tuesdays and Thursdays at 18:00 and false
//! on the same days at 11:59, each on a weekly fixed-rate timer. The timed
//! hunting zone list reads it: zone 18 (Frost Lord's Castle) shows as
//! inactive while it is false (`space/timed_hunting.rs`).
//!
//! Times are UTC here (the server's zone in Java). `getNextDelay` leaves the
//! milliseconds of "now" in place, which only shifts each firing by under a
//! second.
//!
//! Java quirks kept: when the computed moment is already past (the server
//! started on that weekday after that time), `getNextDelay` adds **one day**,
//! not seven. That firing then lands on the following weekday, and the
//! weekly repeat keeps it there until the next restart. Started on a Tuesday
//! at 19:00, the Tuesday switch-on moves to Wednesdays.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const VAR: &str = "AvailableFrostLord";
const DAY_MS: i64 = 86_400_000;
const WEEK_MS: u64 = 7 * DAY_MS as u64;
/// `Calendar.TUESDAY`, `Calendar.THURSDAY`.
const DAYS_OF_WEEK: [i64; 2] = [3, 5];
const ACTIVATION: (i64, i64) = (18, 0);
const DEACTIVATION: (i64, i64) = (11, 59);

/// The four tasks: (event, day of week, (hour, minute), value).
const TASKS: [(&str, i64, (i64, i64), bool); 4] = [
    ("ENABLE_TUESDAY", DAYS_OF_WEEK[0], ACTIVATION, true),
    ("ENABLE_THURSDAY", DAYS_OF_WEEK[1], ACTIVATION, true),
    ("DISABLE_TUESDAY", DAYS_OF_WEEK[0], DEACTIVATION, false),
    ("DISABLE_THURSDAY", DAYS_OF_WEEK[1], DEACTIVATION, false),
];

/// `getNextDelay(dayOfWeek, hour, minute)`.
fn next_delay(now: i64, day_of_week: i64, (hour, minute): (i64, i64)) -> i64 {
    let current = crate::game_loop::upkeep::restart::calendar_day_of_week(now) as i64;
    let days = ((day_of_week + 7) - current) % 7;
    let target_day = now + days * DAY_MS;
    let millis = now.rem_euclid(1000);
    let mut at =
        target_day - target_day.rem_euclid(DAY_MS) + (hour * 60 + minute) * 60_000 + millis;
    if at < now {
        at += DAY_MS;
    }
    at - now
}

pub struct FrostLordAvailability;

impl QuestScript for FrostLordAvailability {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FrostLordAvailability"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FrostCastleZone"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        for (event, day, time, _) in TASKS {
            ctx.add_timer(event, next_delay(now, day, time) as u64, 0, 0);
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(&(event, _, _, value)) = TASKS.iter().find(|t| t.0 == event) else {
            return;
        };
        // `scheduleAtFixedRate(…, period = 7 days)`.
        ctx.add_timer(event, WEEK_MS, 0, 0);
        crate::game_loop::upkeep::global_vars::set(ctx.world, VAR, value);
        tracing::info!("Frost Lord {}.", if value { "enabled" } else { "disabled" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-03, a Tuesday, 00:00 UTC.
    const TUESDAY: i64 = 1_793_664_000_000;
    const HOUR: i64 = 3_600_000;

    #[test]
    fn the_anchor_is_a_tuesday() {
        assert_eq!(
            crate::game_loop::upkeep::restart::calendar_day_of_week(TUESDAY),
            3
        );
    }

    #[test]
    fn a_morning_start_waits_for_the_same_evening() {
        assert_eq!(next_delay(TUESDAY + 9 * HOUR, 3, ACTIVATION), 9 * HOUR);
        // Thursday from Tuesday: two days on.
        assert_eq!(
            next_delay(TUESDAY + 9 * HOUR, 5, ACTIVATION),
            2 * DAY_MS + 9 * HOUR
        );
    }

    #[test]
    fn a_late_start_slips_a_day_not_a_week() {
        // Tuesday 19:00: Tuesday 18:00 has gone, so Wednesday 18:00.
        assert_eq!(next_delay(TUESDAY + 19 * HOUR, 3, ACTIVATION), 23 * HOUR);
    }
}
