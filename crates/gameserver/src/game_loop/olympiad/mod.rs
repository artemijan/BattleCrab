//! Grand Olympiad (G25) — registration, persistence and the period state
//! machine. Java `model/olympiad/{Olympiad, OlympiadManager}`.
//!
//! Covers: `register`/`unregister` into the waiting lists with the eligibility
//! and timing gates; boot load / shutdown save of `olympiad_data` +
//! `olympiad_nobles`; the competition-window schedule (18:00 for 6 h on the
//! weekend competition days) plus the weekly point/match refresh; and the
//! match-making sweep that pairs waiting nobles into stadium matches; and the
//! match run itself — the fighters are ported to the arena, the bout is polled
//! to a result, points transferred and win/loss/draw recorded, and everyone
//! ported back; and the monthly round transitions — at the month end the
//! period flips to validation, the class leaders are crowned heroes, and after
//! the validation day a fresh cycle begins with a clean noble table. The crown
//! persists to the `heroes` table and re-applies on login (so it survives relogs
//! and reaches offline heroes). A match runs the full pre-fight ceremony (the
//! teleport + battle countdowns with their announcements), strips the fighters'
//! buffs on entry, and announces the round's end to everyone online. Only the
//! stadium instancing (needs G27) remains a follow-up.

use crate::config::OlympiadConfig;
use crate::config::olympiad::OlympiadPeriod;
use crate::db::{DbCommand, OlympiadEomRow, OlympiadNobleRow};
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::model::olympiad::NobleStats;
use crate::network::server_packets::{self, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

// --- the competition-period state machine (dist `config/Olympiad.ini`) ---

/// How often the match-making sweep runs while the window is open (Java
/// `OlympiadGameManager` fixed rate).
const GAME_MANAGER_PERIOD_MS: i64 = 30_000;
/// The registration-end notice goes out this long before the window closes
/// (Java `getMillisToCompEnd() - 600000`).
const REGISTRATION_END_LEAD_MS: i64 = 600_000;
/// `getMillisToCompBegin`'s "already inside the window" answer, which a
/// manual start lands in.
const MANUAL_START_DELAY_MS: i64 = 10;
/// `endCompetition` re-checks the running games once a minute.
const COMP_END_WAIT_MS: i64 = 60_000;

/// Java's `LIMIT 10` on every class-leaderboard query. The page has fifteen
/// rows; the rest are blanked.
const LEADER_BOARD_LIMIT: usize = 10;
/// The hero animation played on claiming (Java `new SocialAction(id, 20016)`).
const HERO_SOCIAL_ACTION: i32 = 20016;
/// Java `Hero.ACTION_HERO_GAINED` — the diary entry written by `setHeroGained`.
const HERO_ACTION_GAINED_HERO: i32 = 2;
/// Noon, as milliseconds past midnight (Java `setNewOlympiadEnd` anchors the
/// end at `HOUR_OF_DAY 12`).
const NOON_MS_OF_DAY: i64 = 12 * 3600 * 1000;

/// `Olympiad.setNewOlympiadEnd`: noon today, plus `OlympiadPeriodMultiplier`
/// days, weeks or calendar months, minus one day (the final day is reserved
/// for validation).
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

/// Java `Calendar.add(MONTH, n)`: same day of month `n` months on, clamped to
/// the last day of a shorter month (Jan 31 + 1 → Feb 28/29).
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

/// The per-character variable holding points earned this round but not yet
/// exchanged for marks (Java `Olympiad.UNCLAIMED_OLYMPIAD_POINTS_VAR`).
pub(crate) const UNCLAIMED_POINTS_VAR: &str = "UNCLAIMED_OLYMPIAD_POINTS";

/// Day of week for an epoch-millis instant, 0 = Sunday … 6 = Saturday (epoch
/// day 0, 1970-01-01, was a Thursday → offset 4).
fn day_of_week(now_ms: i64) -> i64 {
    (now_ms.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7)
}

fn ms_of_day(now_ms: i64) -> i64 {
    now_ms.rem_euclid(MILLIS_PER_DAY)
}

/// Whether `now_ms` falls inside a competition window (a competition day,
/// between 18:00 and 18:00 + 6 h).
pub(crate) fn in_comp_window(cfg: &OlympiadConfig, now_ms: i64) -> bool {
    let start = cfg.comp_start_ms_of_day();
    cfg.competition_days.contains(&day_of_week(now_ms))
        && (start..start + cfg.comp_period_ms).contains(&ms_of_day(now_ms))
}

/// The epoch-millis instant the window covering `now_ms` closes.
fn window_end(cfg: &OlympiadConfig, now_ms: i64) -> i64 {
    now_ms - ms_of_day(now_ms) + cfg.comp_start_ms_of_day() + cfg.comp_period_ms
}

/// Milliseconds from `now_ms` to the next competition-day 18:00 strictly in the
/// future (Java `getMillisToCompBegin` / `setNewCompBegin`).
pub(crate) fn next_comp_start_delay_ms(cfg: &OlympiadConfig, now_ms: i64) -> i64 {
    let today_start = now_ms - ms_of_day(now_ms) + cfg.comp_start_ms_of_day();
    for d in 0..8 {
        let candidate = today_start + d * MILLIS_PER_DAY;
        if candidate > now_ms && cfg.competition_days.contains(&day_of_week(candidate)) {
            return candidate - now_ms;
        }
    }
    MILLIS_PER_DAY // unreachable (a competition day always falls within a week)
}

/// Convert a wall-clock delay to a scheduler fire tick (>= next tick).
fn fire_at(world: &World, delay_ms: i64) -> u64 {
    // `.max(1)` on the *ticks*: the Olympiad poll must always land on a later
    // tick, or a zero-delay reschedule would spin inside one tick.
    world.tick + ms_to_ticks(delay_ms).max(1)
}

/// Arm the competition-window and weekly-refresh schedules at boot (Java
/// `Olympiad.init` + `scheduleWeeklyChange`). Called once the persisted state
/// has been applied.
pub(crate) fn schedule_at_boot(world: &mut World) {
    let now = commons::util::now_millis();

    // Weekly refresh: at the persisted instant (or soon, if it has passed).
    let wk_delay = world.olympiad.next_weekly_change - now;
    world.scheduler.schedule(
        fire_at(world, wk_delay),
        ScheduledTask::OlympiadWeeklyChange,
    );

    if world.olympiad.period == 0 {
        // Competition period: arm the window + the month-end round transition.
        arm_comp_schedule(world, now);
        if world.olympiad.olympiad_end <= now {
            // Fresh install, or the end elapsed while the server was down: set a
            // new period boundary rather than ending instantly.
            world.olympiad.olympiad_end = next_olympiad_end(&world.cfg.olympiad, now);
        }
        world.scheduler.schedule(
            fire_at(world, world.olympiad.olympiad_end - now),
            ScheduledTask::OlympiadEnd,
        );
    } else {
        // Validation period: only the transition back to a new cycle is armed.
        world.scheduler.schedule(
            fire_at(world, world.olympiad.validation_end - now),
            ScheduledTask::OlympiadValidationEnd,
        );
    }
}

/// Arm the daily competition window (Java `Olympiad.init`): open it now if we're
/// inside one, otherwise schedule the next start. `_compStart` / `_compEnd`
/// are recorded either way for `//checkolympiad`.
fn arm_comp_schedule(world: &mut World, now: i64) {
    if in_comp_window(&world.cfg.olympiad, now) {
        let end = window_end(&world.cfg.olympiad, now);
        world.olympiad.comp_start_ms = end - world.cfg.olympiad.comp_period_ms;
        world.olympiad.comp_end_ms = end;
        open_comp_window(world, now, end);
    } else {
        schedule_next_comp_start(world, now);
    }
}

/// Java `setNewCompBegin` + the `updateCompStatus` schedule: the next
/// competition-day 18:00, and the window it opens.
fn schedule_next_comp_start(world: &mut World, now: i64) {
    let delay = next_comp_start_delay_ms(&world.cfg.olympiad, now);
    world.olympiad.comp_start_ms = now + delay;
    world.olympiad.comp_end_ms = now + delay + world.cfg.olympiad.comp_period_ms;
    world
        .scheduler
        .schedule(fire_at(world, delay), ScheduledTask::OlympiadCompStart);
}

/// Open the window until `end_ms` (Java `updateCompStatus`' start task):
/// registration and matches are allowed until it closes, and everyone online
/// hears it began. The registration-end notice is armed ten minutes before
/// the close when there is that much window left.
fn open_comp_window(world: &mut World, now: i64, end_ms: i64) {
    world.olympiad.in_comp_period = true;
    let comp_end_tick = fire_at(world, end_ms - now);
    world.olympiad.comp_end_ms = end_ms;
    world.broadcast_to_all_online(&server_packets::ex_olympiad_info(
        1,
        remaining_seconds(world),
    ));
    world.broadcast_to_all_online(&server_packets::system_message_with(
        sm_ids::THE_OLYMPIAD_HAS_BEGUN,
        &[],
    ));
    tracing::info!("Olympiad: competition window open.");
    // `OlympiadGameManager` starts sweeping for matches (Java scheduleAtFixedRate).
    world.scheduler.schedule(
        fire_at(world, GAME_MANAGER_PERIOD_MS),
        ScheduledTask::OlympiadGameManager,
    );
    if world.cfg.olympiad.announce_games {
        world.scheduler.schedule(
            fire_at(world, GAME_MANAGER_PERIOD_MS),
            ScheduledTask::OlympiadAnnouncer,
        );
    }
    let reg_end = end_ms - now - REGISTRATION_END_LEAD_MS;
    if reg_end > 0 {
        world.scheduler.schedule(
            fire_at(world, reg_end),
            ScheduledTask::OlympiadRegistrationEnd,
        );
    }
    world
        .scheduler
        .schedule(comp_end_tick, ScheduledTask::OlympiadCompEnd);
}

/// `Olympiad.getRemainingTime()`: whole seconds until the current or next
/// window closes.
pub(crate) fn remaining_seconds(world: &World) -> i32 {
    (registration::millis_to_comp_end(world) / 1000) as i32
}

/// `EnterWorld`'s `ExOlympiadInfo`: open with the time left while the
/// competition window is, else closed with 0.
pub(crate) fn info_packet(world: &World) -> Vec<u8> {
    if world.cfg.olympiad.enabled && world.olympiad.in_comp_period {
        server_packets::ex_olympiad_info(1, remaining_seconds(world))
    } else {
        server_packets::ex_olympiad_info(0, 0)
    }
}

/// `OlympiadCompStart`: begin the day's competition window, which runs to the
/// recorded `_compEnd` (Java reads `getMillisToCompEnd` when the task fires).
pub(crate) fn handle_comp_start(world: &mut World) {
    if world.olympiad.period != 0 || !world.cfg.olympiad.enabled {
        return;
    }
    let now = commons::util::now_millis();
    let end = if world.olympiad.comp_end_ms > now {
        world.olympiad.comp_end_ms
    } else {
        now + world.cfg.olympiad.comp_period_ms
    };
    open_comp_window(world, now, end);
}

/// `_scheduledRegistrationEnd`: the "registration period has ended" notice.
pub(crate) fn handle_registration_end(world: &mut World) {
    world.broadcast_to_all_online(&server_packets::system_message_with(
        sm_ids::THE_OLYMPIAD_REGISTRATION_PERIOD_HAS_ENDED,
        &[],
    ));
}

/// `OlympiadCompEnd` (Java `endCompetition`): close the window, then wait
/// for the games in progress before the save and the next window. Nothing
/// happens in the validation period.
///
/// The waiting list is not cleared here: the game manager, still sweeping,
/// clears it once every stadium is idle. When no game started this window
/// the manager is cancelled at once and the list survives (Java quirk).
pub(crate) fn handle_comp_end(world: &mut World) {
    if world.olympiad.period != 0 {
        return;
    }
    world.olympiad.in_comp_period = false;
    world.broadcast_to_all_online(&server_packets::ex_olympiad_info(
        0,
        remaining_seconds(world),
    ));
    world.broadcast_to_all_online(&server_packets::system_message_with(
        sm_ids::THE_OLYMPIAD_IS_OVER,
        &[],
    ));
    finish_comp_end(world);
}

/// The rest of `endCompetition`: while a battle started this window is
/// unresolved (`_battleStarted`, cleared by the manager), look again in a
/// minute; then stop the manager, save, and arm the next window.
///
/// Kept from Java: only the manager's out-of-window sweep clears the waiting
/// lists, so with no battle started the manager is stopped before it sweeps
/// and the registrants stay queued into the next window.
pub(crate) fn finish_comp_end(world: &mut World) {
    if world.olympiad.battle_started {
        world.scheduler.schedule(
            fire_at(world, COMP_END_WAIT_MS),
            ScheduledTask::OlympiadCompEndWait,
        );
        return;
    }
    world.scheduler.cancel(&ScheduledTask::OlympiadGameManager);
    world.scheduler.cancel(&ScheduledTask::OlympiadAnnouncer);
    tracing::info!("Olympiad: competition window closed.");
    save_all(world);
    schedule_next_comp_start(world, commons::util::now_millis());
}

/// `Olympiad.startCompetitionNow` (`//olympiad_start`): open a full-length
/// window from now. Refused while one is open, in the validation period, or
/// with the Olympiad disabled.
pub(crate) fn start_competition_now(world: &mut World) -> bool {
    if world.olympiad.in_comp_period || world.olympiad.period != 0 || !world.cfg.olympiad.enabled {
        return false;
    }
    world.scheduler.cancel(&ScheduledTask::OlympiadCompStart);
    let now = commons::util::now_millis();
    // Java backdates `_compStart` by a second so `getMillisToCompBegin` takes
    // the "inside the window" branch and starts in 10 ms.
    world.olympiad.comp_start_ms = now - 1000;
    world.olympiad.comp_end_ms = now + world.cfg.olympiad.comp_period_ms;
    world.scheduler.schedule(
        fire_at(world, MANUAL_START_DELAY_MS),
        ScheduledTask::OlympiadCompStart,
    );
    true
}

/// `Olympiad.endCompetitionNow` (`//olympiad_stop`): close the open window.
///
/// Java sets `_skipCurrentCompWindow` so the re-init does not reopen the
/// window it just closed. The port needs no flag: its next start is always a
/// competition-day 18:00 strictly in the future, which is where Java's
/// `setNewCompBegin` lands too.
pub(crate) fn end_competition_now(world: &mut World) -> bool {
    if !world.olympiad.in_comp_period {
        return false;
    }
    world.scheduler.cancel(&ScheduledTask::OlympiadCompEnd);
    world
        .scheduler
        .cancel(&ScheduledTask::OlympiadRegistrationEnd);
    handle_comp_end(world);
    true
}

/// `OlympiadWeeklyChange`: add the weekly points, reset the weekly match
/// counters (both skipped during the validation period), and reschedule.
pub(crate) fn handle_weekly_change(world: &mut World) {
    let (weekly_points, weekly_period) = (
        world.cfg.olympiad.weekly_points,
        world.cfg.olympiad.weekly_period_ms,
    );
    if world.olympiad.period == 0 {
        for noble in world.olympiad.nobles.values_mut() {
            noble.points += weekly_points;
            noble.comp_done_week = 0;
        }
    }
    let now = commons::util::now_millis();
    world.olympiad.next_weekly_change = now + weekly_period;
    world.scheduler.schedule(
        fire_at(world, weekly_period),
        ScheduledTask::OlympiadWeeklyChange,
    );
}

mod heroes;
pub(crate) mod match_making;
pub(crate) mod matches;
pub(crate) mod observer;
mod registration;
mod season;

pub(crate) use heroes::{
    apply_heroes_loaded, claim_hero, compute_heroes, handle_write_hero_words, on_enter_world,
    send_hero_list, show_hero_diary, store_hero_messages,
};
use matches::is_online;
pub(crate) use matches::{handle_game_manager, in_match};
pub(crate) use observer::{enter_observer, is_observing, leave_observer, send_match_list};
pub(crate) use registration::{register, unregister};
pub(crate) use season::{class_leader_board, handle_olympiad_end, handle_validation_end};

/// Apply the boot-loaded `olympiad_data` + `olympiad_nobles` (Java
/// `Olympiad.load` / `loadNoblesRank`) into the live state.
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
                    // The saved name isn't in `olympiad_nobles`; it is filled in
                    // when the noble next registers (Java reads it via a join).
                    name: String::new(),
                    points: n.points,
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

/// `Olympiad.saveOlympiadStatus` + `saveNobleData` — persist the period row and
/// every noble record. Called on shutdown (and can be called on demand).
pub(crate) fn save_all(world: &World) {
    let oly = &world.olympiad;
    let nobles = oly
        .nobles
        .iter()
        .map(|(&char_id, n)| OlympiadNobleRow {
            char_id,
            class_id: n.class_id,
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
