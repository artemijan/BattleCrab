use super::broadcast_sm;
use super::start_siege;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
use crate::game_loop::world::World;
use data::model::siege::SiegeClanType;
use db::DbCommand;
use network::server_packets::sm_ids;

/// Computed in UTC. `weekday` is `Mon=0..Sun=6`.
pub(crate) fn next_siege_millis(now_millis: i64, weekday: u32, hour: u32) -> i64 {
    let now_day = now_millis.div_euclid(MILLIS_PER_DAY);
    let now_weekday = (now_day + 3).rem_euclid(7);
    let mut delta = (i64::from(weekday) - now_weekday).rem_euclid(7);
    let mut candidate = (now_day + delta) * MILLIS_PER_DAY + i64::from(hour) * MILLIS_PER_HOUR;
    if candidate <= now_millis {
        delta += 7;
        candidate = (now_day + delta) * MILLIS_PER_DAY + i64::from(hour) * MILLIS_PER_HOUR;
    }
    candidate
}

pub(crate) fn schedule_all_at_boot(world: &mut World) {
    let castle_ids: Vec<i32> = world
        .data
        .siege_schedule
        .iter()
        .filter(|(_, e)| e.enabled)
        .map(|(&id, _)| id)
        .collect();
    let now = commons::util::now_millis();
    for castle_id in castle_ids {
        start_auto_task(world, castle_id, now);
    }
}

/// Bumping the generation cancels the previous chain: its hops see a stale
/// generation and stop.
pub(crate) fn start_auto_task(world: &mut World, castle_id: i32, now: i64) {
    let stored = world.castle(castle_id).map_or(0, |c| c.siege_date);
    if stored < now {
        set_next_siege_date(world, castle_id, now);
    }
    super::load_siege_clan(world, castle_id);
    let Some(siege) = world.sieges.get_mut(&castle_id) else {
        return;
    };
    siege.auto_task_gen = siege.auto_task_gen.wrapping_add(1);
    arm_auto_task(world, castle_id, 1000);
}

pub(super) fn save_castle_siege(world: &mut World, castle_id: i32, now: i64) {
    set_next_siege_date(world, castle_id, now);
    let end = now + MILLIS_PER_DAY;
    if let Some(c) = world.castle_mut(castle_id) {
        c.siege_time_registration_end = end;
        c.time_registration_over = false;
        let siege_date = c.siege_date;
        let _ = world.db.send(DbCommand::UpdateCastleSiegeTime {
            castle_id,
            siege_date,
            time_registration_over: false,
            siege_time_registration_end: Some(end),
        });
    }
    start_auto_task(world, castle_id, now);
}

const MILLIS_PER_WEEK: i64 = 7 * MILLIS_PER_DAY;

/// The week runs Sunday to Saturday, and the result is on the whole hour, as
/// the owner's hour list expects.
pub(crate) fn next_siege_date(
    stored: i64,
    now: i64,
    weekday: u32,
    hour: u32,
    cycle_weeks: i32,
) -> i64 {
    let base = if stored < now { now } else { stored };
    let base_day = base.div_euclid(MILLIS_PER_DAY);
    let from_sunday = |wd: i64| (wd + 1).rem_euclid(7);
    let base_wd = (base_day + 3).rem_euclid(7);
    let week_start = base_day - from_sunday(base_wd);
    let mut date = (week_start + from_sunday(i64::from(weekday))) * MILLIS_PER_DAY
        + i64::from(hour) * MILLIS_PER_HOUR;
    if date < now {
        date += i64::from(cycle_weeks) * MILLIS_PER_WEEK;
    }
    date
}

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
    let cycle = world.data.siege_settings.siege_cycle;
    let Some(c) = world.castle_mut(castle_id) else {
        return;
    };
    let next = next_siege_date(c.siege_date, now, entry.weekday, entry.hour, cycle);
    c.siege_date = next;
    let time_registration_over = c.time_registration_over;
    let _ = world.db.send(DbCommand::UpdateCastleSiegeTime {
        castle_id,
        siege_date: next,
        time_registration_over,
        siege_time_registration_end: None,
    });
    broadcast_sm(
        world,
        sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME,
        castle_id,
    );
}

const AUTO_TASK_DAY_MS: i64 = 86_400_000;
/// 3 h 46 m 40 s, not one hour: registration closes and the waiting list is
/// cleared here.
const AUTO_TASK_REG_END_MS: i64 = 13_600_000;
const AUTO_TASK_10_MIN_MS: i64 = 600_000;
const AUTO_TASK_5_MIN_MS: i64 = 300_000;
const AUTO_TASK_10_SEC_MS: i64 = 10_000;

fn arm_auto_task(world: &mut World, castle_id: i32, delay_ms: i64) {
    let chain = world.sieges.get(&castle_id).map_or(0, |s| s.auto_task_gen);
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms,
        ScheduledTask::SiegeStart { castle_id, chain },
    );
}

pub(crate) fn effective_siege_millis(world: &World, castle_id: i32, now_millis: i64) -> i64 {
    let stored = world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .map_or(0, |c| c.siege_date);
    if stored != 0 {
        // The stored date wins even once it is past: that is how the auto-task
        // chain detects that the moment has arrived.
        return stored;
    }
    world
        .data
        .siege_schedule
        .get(&castle_id)
        .filter(|e| e.enabled)
        .map_or(0, |e| next_siege_millis(now_millis, e.weekday, e.hour))
}

pub(super) fn can_pick_siege_time(world: &World, castle_id: i32) -> bool {
    world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .is_some_and(|c| !c.time_registration_over)
}

pub(crate) fn handle_scheduled_siege_start(world: &mut World, castle_id: i32, chain: u32) {
    if world
        .sieges
        .get(&castle_id)
        .is_none_or(|s| s.auto_task_gen != chain)
    {
        return;
    }
    run_auto_task(world, castle_id, commons::util::now_millis());
}

/// The clock is a parameter because the chain converges only as time passes:
/// tests with a fixed clock would loop on one rung.
pub(crate) fn run_auto_task(world: &mut World, castle_id: i32, now: i64) {
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return;
    }

    if can_pick_siege_time(world, castle_id) {
        let reg_remaining = time_registration_end_millis(world, castle_id) - now;
        if reg_remaining > 0 {
            arm_auto_task(world, castle_id, reg_remaining);
            return;
        }
        if let Some(c) = world.castle_mut(castle_id) {
            c.time_registration_over = true;
        }
    }

    let siege_at = effective_siege_millis(world, castle_id, now);
    if siege_at == 0 {
        return;
    }
    let remaining = siege_at - now;

    if remaining > AUTO_TASK_DAY_MS {
        arm_auto_task(world, castle_id, remaining - AUTO_TASK_DAY_MS);
    } else if remaining > AUTO_TASK_REG_END_MS {
        broadcast_sm(
            world,
            sm_ids::THE_REGISTRATION_TERM_FOR_S1_HAS_ENDED,
            castle_id,
        );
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
        // The chain ends here; the spent date stays stored, which keeps
        // registration closed for the length of the siege.
        start_siege(world, castle_id, now);
    }
}

fn time_registration_end_millis(world: &World, castle_id: i32) -> i64 {
    let castle = world.castle(castle_id);
    castle.map_or(0, |c| c.siege_time_registration_end)
}

fn clear_siege_waiting_clans(world: &mut World, castle_id: i32) {
    let waiting: Vec<i32> = world.sieges.get(&castle_id).map_or_default(|s| {
        s.clans
            .iter()
            .filter(|c| c.kind == SiegeClanType::DefenderPending)
            .map(|c| c.clan_id)
            .collect()
    });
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
