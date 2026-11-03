//! The Orc Fortress owner's timers, Java `FortUpdater` as `Fort` schedules
//! it: a periodic update every `FortressPeriodicUpdateFrequency` minutes,
//! which gives the owner's clan `FortressBloodOathCount` Blood Oaths (0 on
//! this dist), and an hourly check that takes the fortress away once it has
//! been held for `FortressMaximumOwnTime` hours.
//!
//! The load schedules both for an owner still within the limit (the first
//! update at the rest of the current period, the first check an hour on);
//! an owner past it is removed a minute after the load. A new owner starts
//! both afresh; no owner stops them.
//!
//! Java quirks kept:
//! - The hourly check runs on after the owner is gone only until the change
//!   of owner cancels it; each run checks the owner is still the clan it was
//!   scheduled for.
//! - The periodic update writes the count even when it adds nothing.
//!
//! Not kept:
//! - The contracted fortress's fee to its castle and supply level (state 2):
//!   fortress 122 never contracts.
//! - The clan's in-memory Blood Oath count: the database adds to its own,
//!   and nothing on this dist reads it (34148 is a merchant, not a
//!   `FortLogistics`).

use crate::db::DbCommand;
use crate::game_loop::siege::{fort_capture, orc_fortress};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const HOUR_MS: i64 = 3_600_000;
/// `Fort.load`'s removal of an owner already past the limit.
const OVERDUE_DELAY_MS: i64 = 60_000;

fn period_ms(world: &World) -> i64 {
    i64::from(world.cfg.feature.fortress_update_frequency.max(1)) * 60_000
}

/// `Fort.getOwnedTime`: whole seconds since the owner took the fortress.
fn owned_time(world: &World, now: i64) -> i64 {
    world
        .orc_fortress
        .as_ref()
        .filter(|f| f.last_owned_time != 0)
        .map_or(0, |f| (now - f.last_owned_time) / 1000)
}

/// Stops the running timers and hands out the sequence the next ones carry.
fn next_seq(world: &mut World) -> Option<u64> {
    let fort = world.orc_fortress.as_mut()?;
    fort.updater_seq += 1;
    Some(fort.updater_seq)
}

fn schedule_periodic(world: &mut World, clan_id: i32, seq: u64, delay_ms: i64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms.max(0)),
        ScheduledTask::FortPeriodicUpdate { clan_id, seq },
    );
}

fn schedule_max_own_time(world: &mut World, clan_id: i32, seq: u64, delay_ms: i64, repeat: bool) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        ScheduledTask::FortMaxOwnTime {
            clan_id,
            seq,
            repeat,
        },
    );
}

/// `Fort.load`, for a fortress with an owner.
pub(crate) fn schedule_at_load(world: &mut World, now: i64) {
    let owner = orc_fortress::owner_clan_id(world);
    let last_owned_time = world.orc_fortress.as_ref().map_or(0, |f| f.last_owned_time);
    if owner == 0 {
        return;
    }
    let Some(seq) = next_seq(world) else {
        return;
    };
    let period = period_ms(world);
    let mut initial = now - last_owned_time;
    // `while (initial > period) initial -= period;`
    if initial > period {
        initial = (initial - 1) % period + 1;
    }
    initial = period - initial;
    let max_own_time = i64::from(world.cfg.feature.fortress_max_own_time);
    if max_own_time <= 0 || owned_time(world, now) < max_own_time * 3600 {
        schedule_periodic(world, owner, seq, initial);
        if max_own_time > 0 {
            schedule_max_own_time(world, owner, seq, HOUR_MS, true);
        }
    } else {
        schedule_max_own_time(world, owner, seq, OVERDUE_DELAY_MS, false);
    }
}

/// `Fort.updateOwnerInDB` with a new owner: both timers start over.
pub(crate) fn schedule_for_new_owner(world: &mut World, clan_id: i32) {
    let Some(seq) = next_seq(world) else {
        return;
    };
    let period = period_ms(world);
    schedule_periodic(world, clan_id, seq, period);
    if world.cfg.feature.fortress_max_own_time > 0 {
        schedule_max_own_time(world, clan_id, seq, HOUR_MS, true);
    }
}

/// `Fort.updateOwnerInDB` without an owner: both timers stop.
pub(crate) fn cancel(world: &mut World) {
    next_seq(world);
}

fn is_current(world: &World, seq: u64) -> bool {
    world
        .orc_fortress
        .as_ref()
        .is_some_and(|f| f.updater_seq == seq)
}

/// `FortUpdater` `PERIODIC_UPDATE`.
pub(crate) fn handle_periodic(world: &mut World, clan_id: i32, seq: u64) {
    if !is_current(world, seq) {
        return;
    }
    let period = period_ms(world);
    schedule_periodic(world, clan_id, seq, period);
    if orc_fortress::owner_clan_id(world) != clan_id {
        return;
    }
    let _ = world.db.send(DbCommand::AddClanBloodOath {
        clan_id,
        count: world.cfg.feature.fortress_blood_oath_count,
    });
}

/// `FortUpdater` `MAX_OWN_TIME`.
pub(crate) fn handle_max_own_time(world: &mut World, clan_id: i32, seq: u64, repeat: bool) {
    handle_max_own_time_at(world, clan_id, seq, repeat, commons::util::now_millis());
}

pub(crate) fn handle_max_own_time_at(
    world: &mut World,
    clan_id: i32,
    seq: u64,
    repeat: bool,
    now: i64,
) {
    if !is_current(world, seq) {
        return;
    }
    if repeat {
        schedule_max_own_time(world, clan_id, seq, HOUR_MS, true);
    }
    if orc_fortress::owner_clan_id(world) != clan_id {
        return;
    }
    let max_own_time = i64::from(world.cfg.feature.fortress_max_own_time);
    if owned_time(world, now) > max_own_time * 3600 {
        // `removeOwner(true)`, then `setFortState(0, 0)`, which the owner's
        // row update has already written.
        fort_capture::remove_owner(world);
    }
}
