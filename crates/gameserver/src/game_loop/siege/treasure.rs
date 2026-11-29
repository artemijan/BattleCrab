//! Java `TreasureManager`: the castles' temporary treasuries
//! (`dynamicTreasury`, fed by the tax) move into their treasuries once a
//! week.
//!
//! - The run reads every castle's `dynamicTreasury` from the table, adds each
//!   positive one to the treasury untaxed, and sets the column to 0.
//! - The next run is kept in `TREASURE_MANAGER_NEXT_RUN`. While it lies
//!   ahead, the run waits for it; otherwise a new date is stored and the run
//!   comes 15 seconds later.
//!
//! Java quirks kept:
//! - the in-memory temporary treasury is not reset, so the next tax payment
//!   writes the old amount back with the new one;
//! - each scheduled run, finding its own date past, stores the next and runs
//!   again 15 seconds later (with nothing left to move);
//! - the date: `Calendar.set(DAY_OF_WEEK, MONDAY)` in Java's default
//!   Sunday-first week, 12:00:00 (the milliseconds kept), then plus
//!   `MONDAY - weekday` days (7 when not positive), counted from today's
//!   weekday. So from a Wednesday it lands on Saturday, and from a Sunday on
//!   Tuesday; only from a Monday is it the next Monday. UTC stands in for the
//!   JVM's zone, as elsewhere in the port.

use crate::db::DbCommand;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::upkeep::global_vars;
use crate::scheduler::ScheduledTask;
use crate::world::World;

const NEXT_RUN_VAR: &str = "TREASURE_MANAGER_NEXT_RUN";

/// The manager's construction, once the global variables are in.
pub(crate) fn start(world: &mut World) {
    next_date(world, commons::util::now_millis());
}

/// `nextDate`.
pub(crate) fn next_date(world: &mut World, now: i64) {
    let next_run = global_vars::get_i64(world, NEXT_RUN_VAR, 0);
    if next_run > now {
        crate::game_loop::time::schedule_in_ms(
            world,
            next_run - now,
            ScheduledTask::TreasureUpdate,
        );
        return;
    }
    let at = java_next_run(now);
    global_vars::set(world, NEXT_RUN_VAR, at);
    crate::game_loop::time::schedule_in_ms(world, 15_000, ScheduledTask::TreasureUpdate);
}

/// The calendar arithmetic of `nextDate` (see the module doc).
pub(crate) fn java_next_run(now: i64) -> i64 {
    let day = now.div_euclid(MILLIS_PER_DAY);
    // `Calendar.DAY_OF_WEEK`: Sunday 1 .. Saturday 7; epoch day 0 was a
    // Thursday (5).
    let weekday = (day + 4).rem_euclid(7) + 1;
    let monday = day - (weekday - 2);
    let mut days = 2 - weekday;
    if days <= 0 {
        days += 7;
    }
    let millis = now.rem_euclid(1000);
    (monday + days) * MILLIS_PER_DAY + 12 * 3_600_000 + millis
}

/// `updateTreasure`'s statements run on the DB thread; the answer comes back
/// as [`on_collected`].
pub(crate) fn handle_update(world: &mut World) {
    let _ = world.db.send(DbCommand::CollectTreasures);
}

/// The rows `updateTreasure` read: each positive amount joins its castle's
/// treasury, then the next date.
pub(crate) fn on_collected(world: &mut World, rows: Vec<(i32, i64)>) {
    for (castle_id, treasure) in rows {
        if treasure > 0 && world.castle(castle_id).is_some() {
            super::treasury::add_to_treasury_no_tax(world, castle_id, treasure);
        }
    }
    next_date(world, commons::util::now_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_2026_11_09_08H: i64 = 1_794_211_200_000;

    #[test]
    fn the_dates_java_computes() {
        // 2026-11-09 was a Monday: the next Monday.
        assert_eq!(
            java_next_run(MON_2026_11_09_08H + 123),
            MON_2026_11_09_08H + 7 * MILLIS_PER_DAY + 4 * 3_600_000 + 123
        );
        // Wednesday 11-11 → Saturday 11-14, 12:00.
        let wed = MON_2026_11_09_08H + 2 * MILLIS_PER_DAY;
        assert_eq!(
            java_next_run(wed),
            MON_2026_11_09_08H + 5 * MILLIS_PER_DAY + 4 * 3_600_000
        );
        // Sunday 11-15 → Tuesday 11-17 (Monday 11-16 plus one).
        let sun = MON_2026_11_09_08H + 6 * MILLIS_PER_DAY;
        assert_eq!(
            java_next_run(sun),
            MON_2026_11_09_08H + 8 * MILLIS_PER_DAY + 4 * 3_600_000
        );
    }
}
