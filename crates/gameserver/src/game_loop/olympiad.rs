use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::world::World;
use data::config::OlympiadConfig;
use data::config::olympiad::OlympiadPeriod;
use data::model::olympiad::NobleStats;
use data::model::rows::OlympiadEomRow;
use data::model::ticks::ms_to_ticks;
use db::{DbCommand, OlympiadNobleRow};
use network::server_packets as sp;
use network::server_packets::sm_ids;

const GAME_MANAGER_PERIOD_MS: i64 = 30_000;
const REGISTRATION_END_BEFORE_CLOSE_MS: i64 = 600_000;
const PENDING_GAMES_WAIT_MS: i64 = 60_000;

const LEADER_BOARD_LIMIT: usize = 10;
const HERO_SOCIAL_ACTION: i32 = 20016;
const HERO_ACTION_GAINED_HERO: i32 = 2;
const NOON_MS_OF_DAY: i64 = 12 * 3600 * 1000;

/// The last day is left out: it is reserved for validation.
pub(crate) fn next_olympiad_end(cfg: &OlympiadConfig, now_ms: i64) -> i64 {
    let noon_today = now_ms - ms_of_day(now_ms) + NOON_MS_OF_DAY;
    let n = cfg.period_multiplier;
    match cfg.period {
        OlympiadPeriod::Day => noon_today + (n - 1) * MILLIS_PER_DAY,
        OlympiadPeriod::Week => noon_today + (7 * n - 1) * MILLIS_PER_DAY,
        OlympiadPeriod::Month => add_calendar_months(noon_today, n) - MILLIS_PER_DAY,
        OlympiadPeriod::Unknown => noon_today,
    }
}

/// Day of month is clamped to the last day of a shorter month.
fn add_calendar_months(ms: i64, n: i64) -> i64 {
    let days = ms.div_euclid(MILLIS_PER_DAY);
    let (y, m, d) = commons::util::civil_from_days(days);
    let months = y * 12 + (m - 1) + n;
    let (ny, nm) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    let nd = d.min(days_in_month(ny, nm));
    commons::util::days_from_civil(ny, nm, nd) * MILLIS_PER_DAY + ms.rem_euclid(MILLIS_PER_DAY)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub(crate) const UNCLAIMED_POINTS_VAR: &str = "UNCLAIMED_OLYMPIAD_POINTS";

/// 0 = Sunday.
fn day_of_week(now_ms: i64) -> i64 {
    (now_ms.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7)
}

fn ms_of_day(now_ms: i64) -> i64 {
    now_ms.rem_euclid(MILLIS_PER_DAY)
}

pub(crate) fn in_comp_window(cfg: &OlympiadConfig, now_ms: i64) -> bool {
    let start = cfg.comp_start_ms_of_day();
    cfg.competition_days.contains(&day_of_week(now_ms))
        && (start..start + cfg.comp_period_ms).contains(&ms_of_day(now_ms))
}

fn window_end(cfg: &OlympiadConfig, now_ms: i64) -> i64 {
    now_ms - ms_of_day(now_ms) + cfg.comp_start_ms_of_day() + cfg.comp_period_ms
}

pub(crate) fn next_comp_start_delay_ms(cfg: &OlympiadConfig, now_ms: i64) -> i64 {
    let today_start = now_ms - ms_of_day(now_ms) + cfg.comp_start_ms_of_day();
    for d in 0..8 {
        let candidate = today_start + d * MILLIS_PER_DAY;
        if candidate > now_ms && cfg.competition_days.contains(&day_of_week(candidate)) {
            return candidate - now_ms;
        }
    }
    MILLIS_PER_DAY
}

fn fire_at(world: &World, delay_ms: i64) -> u64 {
    // At least one tick ahead, or a zero-delay reschedule spins inside one
    // tick.
    world.tick + ms_to_ticks(delay_ms).max(1)
}

pub(crate) fn schedule_at_boot(world: &mut World) {
    schedule_at_boot_at(world, commons::util::now_millis());
}

pub(crate) fn schedule_at_boot_at(world: &mut World, now: i64) {
    if world.olympiad.period == 0 {
        arm_comp_schedule(world, now);
        if world.olympiad.olympiad_end == 0 || world.olympiad.olympiad_end < now {
            begin_round(world, now);
        } else {
            let wk_delay = world.olympiad.next_weekly_change - now;
            world.scheduler.schedule(
                fire_at(world, wk_delay),
                ScheduledTask::OlympiadWeeklyChange,
            );
        }
        world.scheduler.schedule(
            fire_at(world, world.olympiad.olympiad_end - now),
            ScheduledTask::OlympiadEnd,
        );
    } else {
        world.scheduler.schedule(
            fire_at(world, world.olympiad.validation_end - now),
            ScheduledTask::OlympiadValidationEnd,
        );
    }
}

fn arm_comp_schedule(world: &mut World, now: i64) {
    if in_comp_window(&world.cfg.olympiad, now) {
        open_comp_window(world, now);
    } else {
        world.scheduler.schedule(
            fire_at(world, next_comp_start_delay_ms(&world.cfg.olympiad, now)),
            ScheduledTask::OlympiadCompStart,
        );
    }
}

fn open_comp_window(world: &mut World, now: i64) {
    world.olympiad.in_comp_period = true;
    let left = window_end(&world.cfg.olympiad, now) - now;
    world.olympiad.comp_end_tick = fire_at(world, left);
    world
        .scheduler
        .schedule(world.olympiad.comp_end_tick, ScheduledTask::OlympiadCompEnd);
    world.broadcast_to_all_online(&sp::system_message_with(sm_ids::SHARPEN_YOUR_SWORDS_TIGHTEN_THE_STITCHING_IN_YOUR_ARMOR_AND_MAKE_HASTE_TO_A_OLYMPIAD_MANAGER_BATTLES_IN_THE_OLYMPIAD_GAMES_ARE_NOW_TAKING_PLACE, &[]));
    tracing::info!("Olympiad: competition window open.");
    world.scheduler.schedule(
        fire_at(world, GAME_MANAGER_PERIOD_MS),
        ScheduledTask::OlympiadGameManager,
    );
    if left > REGISTRATION_END_BEFORE_CLOSE_MS {
        world.scheduler.schedule(
            fire_at(world, left - REGISTRATION_END_BEFORE_CLOSE_MS),
            ScheduledTask::OlympiadRegistrationEnd,
        );
    }
}

pub(crate) fn handle_registration_end(world: &World) {
    world.broadcast_to_all_online(&sp::system_message_with(
        sm_ids::THE_OLYMPIAD_REGISTRATION_PERIOD_HAS_ENDED,
        &[],
    ));
}

pub(crate) fn handle_comp_start(world: &mut World) {
    if world.olympiad.period != 0 || world.olympiad.in_comp_period {
        return;
    }
    open_comp_window(world, commons::util::now_millis());
}

pub(crate) fn handle_comp_end(world: &mut World) {
    if world.olympiad.in_comp_period {
        world.olympiad.in_comp_period = false;
        world.broadcast_to_all_online(&sp::system_message_with(
            sm_ids::MUCH_CARNAGE_HAS_BEEN_LEFT_FOR_THE_CLEANUP_CREW_OF_THE_OLYMPIAD_STADIUM_BATTLES_IN_THE_OLYMPIAD_GAMES_ARE_NOW_OVER,
            &[],
        ));
        tracing::info!("Olympiad: competition window closed.");
    }
    if !world.olympiad.matches.is_empty() {
        world.scheduler.schedule(
            fire_at(world, PENDING_GAMES_WAIT_MS),
            ScheduledTask::OlympiadCompEnd,
        );
        return;
    }
    world.olympiad.non_class_registers.clear();
    world.olympiad.class_registers.clear();
    world.olympiad.delayed_sweeps = 0;
    save_all(world);
    if world.olympiad.period != 0 {
        return;
    }
    let now = commons::util::now_millis();
    world.scheduler.schedule(
        fire_at(world, next_comp_start_delay_ms(&world.cfg.olympiad, now)),
        ScheduledTask::OlympiadCompStart,
    );
}

/// The cap is what the bouts could have brought plus four weeks' allowance.
fn clamp_points(cfg: &OlympiadConfig, points: i32, comp_done: i32) -> i32 {
    let from_bouts = cfg.max_points.saturating_mul(comp_done);
    let allowance = cfg.weekly_points.saturating_mul(4);
    points.clamp(0, from_bouts.saturating_add(allowance).max(0))
}

/// Points and counter resets are skipped during the validation period.
pub(crate) fn handle_weekly_change(world: &mut World) {
    let now = commons::util::now_millis();
    // A new round has moved the refresh on, with a task of its own.
    if now + 1000 < world.olympiad.next_weekly_change {
        return;
    }
    if world.olympiad.period == 0 {
        let cfg = &world.cfg.olympiad;
        for noble in world.olympiad.nobles.values_mut() {
            noble.points = clamp_points(cfg, noble.points + cfg.weekly_points, noble.comp_done);
            noble.comp_done_week = 0;
        }
    }
    arm_weekly_change(world, now, world.cfg.olympiad.weekly_period_ms);
}

fn arm_weekly_change(world: &mut World, now: i64, delay: i64) {
    world.olympiad.next_weekly_change = now + delay;
    world
        .scheduler
        .schedule(fire_at(world, delay), ScheduledTask::OlympiadWeeklyChange);
}

fn begin_round(world: &mut World, now: i64) {
    world.broadcast_to_all_online(&sp::system_message_with(
        sm_ids::ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_STARTED,
        &[sp::SmParam::Int(world.olympiad.current_cycle)],
    ));
    let cfg = &world.cfg.olympiad;
    let short = match cfg.period {
        OlympiadPeriod::Day => cfg.period_multiplier < 14,
        OlympiadPeriod::Week => cfg.period_multiplier <= 1,
        _ => false,
    };
    let delay = cfg.weekly_period_ms / if short { 2 } else { 1 };
    world.olympiad.olympiad_end = next_olympiad_end(cfg, now);
    arm_weekly_change(world, now, delay);
}

mod heroes;
pub(crate) mod matches;
mod observer;
pub(crate) mod registration;
mod season;
pub(crate) mod stadium;
mod verdict;

pub(crate) use heroes::{
    apply_hero_fights, apply_heroes_loaded, claim_hero, compute_heroes,
    handle_request_write_hero_words, on_enter_world, record_hero_diary, send_hero_list,
    show_hero_diary, show_hero_fights,
};
use matches::is_online;
pub(crate) use matches::{handle_game_manager, handle_game_task, in_match};
#[cfg(test)]
pub(crate) use observer::enter_observer;
pub(crate) use observer::{
    change_arena, is_observing, leave_observer, send_match_list, watch_match,
};
use registration::send_sm_int;
pub(crate) use registration::{register, unregister};
pub(crate) use season::{class_leader_board, handle_olympiad_end, handle_validation_end};
pub(crate) use stadium::announce_next;

pub(crate) const SCRIPTS: [&str; 3] = ["OlyBuffer", "OlyManager", "MonumentOfHeroes"];

pub(crate) fn apply_loaded(
    world: &mut World,
    current_cycle: i32,
    period: i32,
    olympiad_end: i64,
    validation_end: i64,
    next_weekly_change: i64,
    nobles: Vec<OlympiadNobleRow>,
    eom: Vec<OlympiadEomRow>,
) {
    let cfg = &world.cfg.olympiad;
    let oly = &mut world.olympiad;
    oly.eom_nobles = eom;
    oly.current_cycle = current_cycle;
    oly.period = period;
    oly.olympiad_end = olympiad_end;
    oly.validation_end = validation_end;
    oly.next_weekly_change = next_weekly_change;
    oly.nobles = nobles
        .into_iter()
        .map(|n| {
            (
                n.char_id,
                NobleStats {
                    class_id: n.class_id,
                    name: n.name,
                    points: clamp_points(cfg, n.points, n.comp_done),
                    comp_done: n.comp_done,
                    comp_won: n.comp_won,
                    comp_lost: n.comp_lost,
                    comp_drawn: n.comp_drawn,
                    comp_done_week: n.comp_done_week,
                },
            )
        })
        .collect();
    tracing::info!(
        "GameLoop: loaded Olympiad (cycle {current_cycle}, period {period}, {} nobles).",
        world.olympiad.nobles.len()
    );
}

/// With the Olympiad disabled nothing was loaded, so nothing is saved over the
/// stored cycle.
pub(crate) fn save_all(world: &World) {
    if !world.cfg.olympiad.enabled {
        return;
    }
    let oly = &world.olympiad;
    let nobles = oly
        .nobles
        .iter()
        .map(|(&char_id, n)| OlympiadNobleRow {
            char_id,
            class_id: n.class_id,
            name: n.name.clone(),
            points: n.points,
            comp_done: n.comp_done,
            comp_won: n.comp_won,
            comp_lost: n.comp_lost,
            comp_drawn: n.comp_drawn,
            comp_done_week: n.comp_done_week,
        })
        .collect();
    let _ = world.db.send(DbCommand::SaveOlympiad {
        current_cycle: oly.current_cycle,
        period: oly.period,
        olympiad_end: oly.olympiad_end,
        validation_end: oly.validation_end,
        next_weekly_change: oly.next_weekly_change,
        nobles,
    });
}
