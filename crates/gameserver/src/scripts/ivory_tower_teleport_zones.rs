//! `ai/areas/Hellbound/IvoryTowerTeleportZones`: the four `hellbound_tp_*`
//! teleport zones in the Ivory Tower basement are open on Saturdays from
//! 10:00, and close at the start of Sunday.
//!
//! Calendar maths follow Java's `Calendar` calls step for step, in UTC
//! (Java uses the server's local time zone).
//!
//! Java quirks kept: `Calendar.HOUR` is the 12-hour field, so `set(HOUR, 10)`
//! and `set(HOUR, 0)` keep the current AM/PM. A server started on any
//! afternoon schedules its weekly check for Saturday 22:00 rather than 10:00.
//! A close armed from an afternoon (a Saturday-afternoon start, or a 22:00
//! check) lands on Sunday 12:00 rather than 00:00.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::world::World;

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;
const WEEK_MS: i64 = 7 * DAY_MS;
const ZONE_NAMES: [&str; 4] = [
    "hellbound_tp_1",
    "hellbound_tp_2",
    "hellbound_tp_3",
    "hellbound_tp_4",
];
const CHECK_CONDITION: &str = "CHECK_CONDITION";
const DISABLE_ZONES: &str = "DISABLE_ZONES";

pub struct IvoryTowerTeleportZones;

/// `Calendar.HOUR_OF_DAY` of an instant.
fn hour_of_day(millis: i64) -> i64 {
    millis.rem_euclid(DAY_MS) / HOUR_MS
}

/// `calendar.set(Calendar.HOUR, hour)` on an instant already cut to the hour:
/// the hour within the instant's own AM/PM half.
fn set_hour_12(millis: i64, hour: i64) -> i64 {
    let day = millis - millis.rem_euclid(DAY_MS);
    let pm = if hour_of_day(millis) >= 12 { 12 } else { 0 };
    day + (pm + hour) * HOUR_MS
}

fn saturday_after_ten(millis: i64) -> bool {
    crate::game_loop::upkeep::restart::calendar_day_of_week(millis) == 7
        && hour_of_day(millis) >= 10
}

fn set_zones(world: &mut World, enabled: bool) {
    for name in ZONE_NAMES {
        crate::game_loop::space::zones::set_zone_enabled_by_name(world, name, enabled);
    }
}

/// `closeZones`' instant: the start of the next day, in Java's 12-hour
/// arithmetic.
fn close_at(now: i64) -> i64 {
    let tomorrow = now + DAY_MS;
    set_hour_12(tomorrow - tomorrow.rem_euclid(HOUR_MS), 0)
}

/// The constructor's first `checkCondition` instant.
fn first_check_at(now: i64) -> i64 {
    // Minute, second and millisecond cleared.
    let hour = now - now.rem_euclid(HOUR_MS);
    if saturday_after_ten(now) {
        set_hour_12(hour + WEEK_MS, 10)
    } else {
        let dow = crate::game_loop::upkeep::restart::calendar_day_of_week(now) as i64;
        set_hour_12(hour + (7 - dow) * DAY_MS, 10)
    }
}

fn close_zones(ctx: &mut QuestCtx) {
    let now = ctx.world.now_millis();
    ctx.add_timer(DISABLE_ZONES, (close_at(now) - now).max(0) as u64, 0, 0);
}

impl QuestScript for IvoryTowerTeleportZones {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "IvoryTowerTeleportZones"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Hellbound"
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
        if saturday_after_ten(now) {
            set_zones(ctx.world, true);
            close_zones(ctx);
        } else {
            set_zones(ctx.world, false);
        }
        let first = first_check_at(now);
        ctx.add_timer(CHECK_CONDITION, (first - now).max(0) as u64, 0, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            // `scheduleAtFixedRate(checkCondition, …, 7 days)`.
            CHECK_CONDITION => {
                ctx.add_timer(CHECK_CONDITION, WEEK_MS as u64, 0, 0);
                if saturday_after_ten(ctx.world.now_millis()) {
                    set_zones(ctx.world, true);
                    close_zones(ctx);
                }
            }
            DISABLE_ZONES => set_zones(ctx.world, false),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-07 is a Saturday (UTC).
    const SAT: i64 = 1_794_009_600_000;

    fn at(day_offset: i64, hour: i64, minute: i64) -> i64 {
        SAT + day_offset * DAY_MS + hour * HOUR_MS + minute * 60_000
    }

    #[test]
    fn the_anchor_is_a_saturday() {
        assert_eq!(
            crate::game_loop::upkeep::restart::calendar_day_of_week(SAT),
            7
        );
    }

    #[test]
    fn a_morning_start_checks_saturday_at_ten() {
        // Monday 09:30 → Saturday 10:00.
        assert_eq!(first_check_at(at(2, 9, 30)), at(7, 10, 0));
        // Saturday 08:15, before the gates open → today 10:00.
        assert_eq!(first_check_at(at(0, 8, 15)), at(0, 10, 0));
    }

    #[test]
    fn an_afternoon_start_checks_saturday_at_twenty_two() {
        // Monday 14:00: `set(HOUR, 10)` keeps PM.
        assert_eq!(first_check_at(at(2, 14, 0)), at(7, 22, 0));
        // Saturday 15:20, gates open: next week, also 22:00.
        assert_eq!(first_check_at(at(0, 15, 20)), at(7, 22, 0));
        // Saturday 10:45: next Saturday 10:00.
        assert_eq!(first_check_at(at(0, 10, 45)), at(7, 10, 0));
    }

    #[test]
    fn the_close_lands_on_sunday_midnight_or_noon() {
        assert_eq!(close_at(at(0, 10, 0)), at(1, 0, 0));
        assert_eq!(close_at(at(0, 22, 0)), at(1, 12, 0));
    }
}
