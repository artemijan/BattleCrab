//! The automatic weekly schedule (`SiegeSchedule.xml`): boot scheduling,
//! `Siege.startAutoTask` countdown chain, and the owner hour-picking window.

use super::broadcast_sm;
use super::start_siege;
use crate::db::DbCommand;
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
use crate::model::siege::SiegeClanType;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Java `setNextSiegeDate`'s calendar arithmetic, in UTC (the port's clock;
/// Java uses the server's zone). From the stored date, or now when that is
/// past: `set(DAY_OF_WEEK, day)` moves within the current week, then the
/// hour, minute 0 and second 0. When that lands before now,
/// `add(WEEK_OF_YEAR, SiegeCycle)`.
///
/// The week is taken as Sunday-first (`Locale.US`), so from any day but a
/// Sunday before the hour, Sunday is behind and the cycle's two weeks are
/// added; that is the "two weeks from now" Java's comment names.
/// Kept from Java: the millisecond field is never cleared, so the date
/// keeps the start moment's milliseconds (hence the 1-second window in
/// `getSiegeDates`).
///
/// `weekday` is `Mon=0..Sun=6`. 1970-01-01 (epoch day 0) was a Thursday.
pub(crate) fn next_siege_date(date: i64, now: i64, weekday: u32, hour: u32, cycle: i32) -> i64 {
    let from = if date < now { now } else { date };
    let day = from.div_euclid(MILLIS_PER_DAY);
    // Sunday-first index: Thursday (epoch) is 4.
    let index = (day + 4).rem_euclid(7);
    let target = i64::from((weekday + 1) % 7);
    let mut at = (day - index + target) * MILLIS_PER_DAY
        + i64::from(hour) * MILLIS_PER_HOUR
        + from.rem_euclid(1000);
    if at < now {
        at += i64::from(cycle) * 7 * MILLIS_PER_DAY;
    }
    at
}

/// Arm each enabled castle's auto-task (Java's `Siege` constructor runs
/// `startAutoTask` only for an enabled schedule). Called once the
/// per-castle `Siege`s exist (the `SiegesLoaded` boot handler).
pub(crate) fn schedule_all_at_boot(world: &mut World) {
    let mut castle_ids: Vec<i32> = world
        .data
        .siege_schedule
        .iter()
        .filter(|(_, e)| e.enabled)
        .map(|(&id, _)| id)
        .collect();
    // `CastleManager` loads the castles by id, so the `maxConcurrent`
    // registry fills in that order.
    castle_ids.sort_unstable();
    for castle_id in castle_ids {
        start_auto_task(world, castle_id);
    }
}

/// Java `Siege.startAutoTask()`: correct a past date, then arm the start
/// chain and the info task.
fn start_auto_task(world: &mut World, castle_id: i32) {
    let now = commons::util::now_millis();
    correct_siege_date_time(world, castle_id, now);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.auto_task_seq += 1;
    }
    arm_auto_task(world, castle_id, 1000);
    start_info_task(world, castle_id, now);
}

/// Java `correctSiegeDateTime()`: a date the clock has passed (the server
/// was down through it) moves to the next one, and is saved.
fn correct_siege_date_time(world: &mut World, castle_id: i32, now: i64) {
    if siege_date(world, castle_id) < now {
        set_next_siege_date(world, castle_id, now);
        save_siege_date(world, castle_id, now);
    }
}

/// Java `Siege.setNextSiegeDate()`. The castle's date moves even when the
/// day is full (Java mutates the castle's own `Calendar`); only a date under
/// `maxConcurrent` is registered, announced and opens registration.
fn set_next_siege_date(world: &mut World, castle_id: i32, now: i64) {
    let Some(entry) = world
        .data
        .siege_schedule
        .get(&castle_id)
        .copied()
        .filter(|e| e.enabled)
    else {
        return;
    };
    let date = next_siege_date(
        siege_date(world, castle_id),
        now,
        entry.weekday,
        entry.hour,
        world.cfg.siege.siege_cycle,
    );
    if let Some(c) = world.castle_mut(castle_id) {
        c.siege_date = date;
    }
    // `CastleManager.getSiegeDates`: registered dates within a second.
    let concurrent = world
        .sieges
        .values()
        .filter_map(|s| s.registered_date)
        .filter(|d| (d - date).abs() < 1000)
        .count();
    let open = (concurrent as i64) < i64::from(entry.max_concurrent);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        if open {
            siege.registered_date = Some(date);
        }
        siege.registration_over = !open;
    }
    if open {
        broadcast_sm(
            world,
            sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME,
            castle_id,
        );
    }
}

/// Java `Siege.saveSiegeDate()`: persist the date and the hour-picking
/// window, and re-arm the info task. (Java also re-arms a pending start
/// chain; the port's chain re-reads the date on every hop instead.)
pub(super) fn save_siege_date(world: &mut World, castle_id: i32, now: i64) {
    start_info_task(world, castle_id, now);
    let Some(c) = world.castle(castle_id) else {
        return;
    };
    let cmd = DbCommand::UpdateCastleSiegeTime {
        castle_id,
        siege_date: c.siege_date,
        time_registration_over: c.time_registration_over,
        siege_time_registration_end: Some(c.siege_time_registration_end),
    };
    let _ = world.db.send(cmd);
}

/// Java `Siege.saveCastleSiege()`, at the end of a siege (or one cancelled
/// for want of attackers): the next date, 24 hours for the owner to pick
/// the hour, saved, and the auto-task restarted.
pub(super) fn save_castle_siege(world: &mut World, castle_id: i32) {
    let now = commons::util::now_millis();
    set_next_siege_date(world, castle_id, now);
    if let Some(c) = world.castle_mut(castle_id) {
        c.siege_time_registration_end = now + MILLIS_PER_DAY;
        c.time_registration_over = false;
    }
    save_siege_date(world, castle_id, now);
    start_auto_task(world, castle_id);
}

// --- `Siege.startAutoTask` / `ScheduleStartSiegeTask` -----------------------
//
// Java does **not** arm one timer for the siege moment. It arms a chain that
// re-reads `getSiegeDate()` every time it fires and re-arms itself closer and
// closer, only calling `startSiege()` once the date has actually passed.
//
// That design is why the owner's chosen hour is honored without any timer
// cancellation: a hop armed against the old date simply re-reads the new one
// when it wakes and re-arms accordingly. This port previously armed a single
// fire-at-the-computed-tick task, which is what made the chosen hour unreachable
// — the fix is the chain, not a cancellable scheduler.

/// Java's ladder rungs, in milliseconds remaining before the siege.
const AUTO_TASK_DAY_MS: i64 = 86_400_000;
/// Java's second rung. Its comment reads "Prepare task for 1 hr left before
/// siege start", but the literal is `13600000` — 3 h 46 m 40 s, an apparent
/// stray digit in `3600000`. The **value** is what the server runs on, so the
/// value is what is ported: this is the moment attacker/defender registration
/// closes and the waiting list is cleared, and moving it to a true hour would
/// silently give clans 2 h 46 m more to register than retail does.
const AUTO_TASK_REG_END_MS: i64 = 13_600_000;
const AUTO_TASK_10_MIN_MS: i64 = 600_000;
const AUTO_TASK_5_MIN_MS: i64 = 300_000;
const AUTO_TASK_10_SEC_MS: i64 = 10_000;

/// Schedule the next hop of the auto-task chain, `delay_ms` from now.
fn arm_auto_task(world: &mut World, castle_id: i32, delay_ms: i64) {
    let seq = world.sieges.get(&castle_id).map_or(0, |s| s.auto_task_seq);
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms,
        ScheduledTask::SiegeStart { castle_id, seq },
    );
}

/// Java `castle.getSiegeDate()`: the stored date, 0 for an unknown castle.
pub(crate) fn siege_date(world: &World, castle_id: i32) -> i64 {
    world.castle(castle_id).map_or(0, |c| c.siege_date)
}

/// Java `Siege.startInfoTask()`: (re)arm the HUD broadcast for an hour
/// before the castle's siege date, at once when that is already past.
pub(crate) fn start_info_task(world: &mut World, castle_id: i32, now: i64) {
    let date = siege_date(world, castle_id);
    let Some(siege) = world.sieges.get_mut(&castle_id) else {
        return;
    };
    siege.info_task_seq += 1;
    let seq = siege.info_task_seq;
    crate::game_loop::time::schedule_in_ms(
        world,
        (date - now - 3_600_000).max(0),
        ScheduledTask::SiegeInfo { castle_id, seq },
    );
}

/// The info task firing: `sendSiegeInfo(player, castleId)` for everyone.
pub(crate) fn on_siege_info_task(world: &mut World, castle_id: i32, seq: u64) {
    if world.sieges.get(&castle_id).map(|s| s.info_task_seq) != Some(seq) {
        return;
    }
    let now = commons::util::now_millis();
    if let Some(pkt) = super::castle_war::siege_hud_info(world, castle_id, now) {
        world.broadcast_to_all_online(&pkt);
    }
}

/// Whether the castle owner may still pick the siege hour (Java
/// `!isTimeRegistrationOver`).
pub(super) fn can_pick_siege_time(world: &World, castle_id: i32) -> bool {
    world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .is_some_and(|c| !c.time_registration_over)
}

/// One hop of Java's `ScheduleStartSiegeTask.run()`.
///
/// Every wake-up **re-reads the siege date** and decides afresh: re-arm closer,
/// or start. That is what makes the owner's chosen hour work — a hop armed
/// against the fixed schedule wakes up, sees the new date, and re-arms for it.
///
/// The ladder is Java's, rung for rung. Each rung wakes at the moment the
/// *next* rung's threshold is reached, so the chain converges on the siege
/// instead of spinning.
pub(crate) fn handle_scheduled_siege_start(world: &mut World, castle_id: i32, seq: u64) {
    if world.sieges.get(&castle_id).map(|s| s.auto_task_seq) != Some(seq) {
        return; // a cancelled chain
    }
    run_auto_task(world, castle_id, commons::util::now_millis());
}

/// [`handle_scheduled_siege_start`] with the clock passed in.
///
/// The seam is load-bearing for tests, not cosmetic: the chain only converges
/// because real time passes between hops. Driving it with a fixed wall clock
/// re-computes the same rung forever, so a test that "fires the handler N
/// times" would spin rather than reach the siege.
pub(crate) fn run_auto_task(world: &mut World, castle_id: i32, now: i64) {
    // Java's first line: a siege already running owns the castle's state.
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return;
    }

    // The owner's hour-picking window, which closes 24 h after the last siege
    // ended. While it is open the chain just waits it out.
    if can_pick_siege_time(world, castle_id) {
        let reg_remaining = time_registration_end_millis(world, castle_id) - now;
        if reg_remaining > 0 {
            arm_auto_task(world, castle_id, reg_remaining);
            return;
        }
        // Java `endTimeRegistration(true)` — the automatic close does **not**
        // save; the flag is re-derived at the next boot from the siege date.
        if let Some(c) = world.castle_mut(castle_id) {
            c.time_registration_over = true;
        }
    }

    let remaining = siege_date(world, castle_id) - now;

    if remaining > AUTO_TASK_DAY_MS {
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_DAY_MS);
    } else if remaining > AUTO_TASK_REG_END_MS {
        // The 24 h rung is where attacker/defender registration closes.
        broadcast_sm(
            world,
            sm_ids::THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED,
            castle_id,
        );
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.registration_over = true;
        }
        clear_siege_waiting_clans(world, castle_id);
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_REG_END_MS);
    } else if remaining > AUTO_TASK_10_MIN_MS {
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_10_MIN_MS);
    } else if remaining > AUTO_TASK_5_MIN_MS {
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_5_MIN_MS);
    } else if remaining > AUTO_TASK_10_SEC_MS {
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_10_SEC_MS);
    } else if remaining > 0 {
        arm_auto_task(world, castle_id, remaining);
    } else {
        // The chain ends here; `endSiege`'s `saveCastleSiege` (or the
        // cancel for want of attackers) starts the next one.
        start_siege(world, castle_id);
    }
}

/// Java `Siege.getTimeRegistrationOverDate()` — the deadline for the owner to
/// pick the siege hour, stamped `now + 1 day` when the previous siege ended
/// (`castle.regTimeEnd`).
fn time_registration_end_millis(world: &World, castle_id: i32) -> i64 {
    world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .map(|c| c.siege_time_registration_end)
        .unwrap_or(0)
}

/// Java `Siege.clearSiegeWaitingClan()` — drop every defender still awaiting the
/// owner's approval (`siege_clans.type = 2`) once registration closes. An
/// unapproved defender does not become one by default.
fn clear_siege_waiting_clans(world: &mut World, castle_id: i32) {
    let waiting: Vec<i32> = world
        .sieges
        .get(&castle_id)
        .map(|s| {
            s.clans
                .iter()
                .filter(|c| c.kind == SiegeClanType::DefenderPending)
                .map(|c| c.clan_id)
                .collect()
        })
        .unwrap_or_default();
    if waiting.is_empty() {
        return;
    }
    if let Some(s) = world.sieges.get_mut(&castle_id) {
        s.clans.retain(|c| c.kind != SiegeClanType::DefenderPending);
    }
    for clan_id in waiting {
        let _ = world
            .db
            .send(DbCommand::RemoveSiegeClan { castle_id, clan_id });
    }
}
