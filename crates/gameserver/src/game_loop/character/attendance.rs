//! Port of the attendance check (`Player.getAttendanceInfo` /
//! `setAttendanceInfo` / the attendance delay, the `attendance` client
//! packets, `EnterWorld`'s attendance block and
//! `DailyResetManager.resetAttendanceRewards`).
//!
//! With `EnableAttendanceRewards`, `data/AttendanceRewards.xml` lists one
//! reward per day. The progress is three variables, the character's or, with
//! `AttendanceRewardsShareAccount`, the account's: `ATTENDANCE_INDEX` (days
//! taken), `ATTENDANCE_DATE` and `ATTENDANCE_LOOP_RESET`.
//!
//! Normal mode: a day's reward is free once the last one's `ATTENDANCE_DATE`
//! (the next 06:30 after it was taken) has passed. The client asks for a day,
//! and every day before it that was not taken comes with it.
//!
//! Real-days mode (`AttendanceRewardsMatchRealDays`): the cycle starts on
//! `AttendanceCycleStartDay` of each month and each day is a calendar day.
//! The first day not taken is free once a day, `AttendanceRewardDelay`
//! minutes after login; the days missed after it cost 100 L-Coin each,
//! through the check request. `ATTENDANCE_DATE` is when the free day was
//! last taken.
//!
//! The 06:30 reset and the calendar are UTC, like the rest of the port
//! (Java uses the server's zone).
//!
//! Java quirks kept:
//! - Normal mode's reset goes back a day only before 06:30 when the minute is
//!   also under 30 (`hour < 6 && minute < 30`), so from 00:30 to 06:00, minutes
//!   30 to 59 of each hour use today's 06:30, still ahead, and no reward is
//!   free.
//! - The next 06:30 keeps the seconds and milliseconds of the moment the
//!   reward was taken, so that 06:30:00 does not pass it: without the daily
//!   reset clearing `ATTENDANCE_DATE`, the next day's reward would wait for
//!   the 06:30 after.
//! - Normal mode's check request only takes the 100 L-Coin and answers
//!   `ExVipAttendanceCheck`; it gives nothing.
//! - Normal mode's reward request takes any day up to the last, the days
//!   before it included, whatever today's day is.
//! - Every read of the progress can write it: past the last day with the
//!   loop on, or a new real-days cycle, resets it, `ExVipAttendanceList`'s
//!   read too.
//! - The reward-ready notice reads the progress from login, not from when it
//!   fires: a reward taken in between still gets the notice.
//! - The daily reset clears `ATTENDANCE_DATE` whether the attendance is on or
//!   not; in real-days mode that starts a new cycle at the next read.
//! - The sharing runs unless both `OfflineDisconnectSameAccount` and
//!   `OfflinePlayDisconnectSameAccount` are on, though either alone already
//!   keeps that kind of character out of the world at login.

use commons::network::PacketReader;
use commons::util::{civil_from_days, civil_from_millis, days_from_civil};

use crate::data::item_data::LCOIN_ID;
use crate::game_loop::World;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
use crate::model::Player;
use crate::model::components::player::{AccountVariables, Attendance, PlayerVariables};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};

/// `PlayerVariables.ATTENDANCE_DATE`.
pub(crate) const ATTENDANCE_DATE: &str = "ATTENDANCE_DATE";
/// `PlayerVariables.ATTENDANCE_INDEX`.
pub(crate) const ATTENDANCE_INDEX: &str = "ATTENDANCE_INDEX";
/// `PlayerVariables.ATTENDANCE_LOOP_RESET`.
pub(crate) const ATTENDANCE_LOOP_RESET: &str = "ATTENDANCE_LOOP_RESET";

/// The L-Coin a check costs, fixed by the client.
const CHECK_FEE: i64 = 100;

/// Java `AttendanceInfoHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AttendanceInfo {
    pub index: i32,
    pub available: bool,
    /// Real-days mode: the days after the free one that can be bought.
    pub missed: i32,
    /// Real-days mode: today's day of the cycle, 1-based; the index in
    /// normal mode.
    pub cycle_day: i32,
}

fn get_long(world: &World, oid: i32, key: &str) -> i64 {
    if world.cfg.attendance.share_account {
        helpers::account_var_int(world, oid, key, 0i64)
    } else {
        world
            .objects
            .get_component::<PlayerVariables>(&oid)
            .map_or(0, |v| v.get_long(key, 0))
    }
}

fn get_bool(world: &World, oid: i32, key: &str) -> bool {
    if world.cfg.attendance.share_account {
        world
            .objects
            .get_component::<AccountVariables>(&oid)
            .and_then(|v| v.0.get(key))
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    } else {
        world
            .objects
            .get_component::<PlayerVariables>(&oid)
            .is_some_and(|v| v.get_bool(key, false))
    }
}

fn set(world: &mut World, oid: i32, key: &str, value: impl ToString) {
    if world.cfg.attendance.share_account {
        helpers::set_account_var_int(world, oid, key, value.to_string());
    } else {
        helpers::set_player_var(world, oid, key, value.to_string());
    }
}

/// The three variables at a fresh start: day 1, never taken.
fn reset_progress(world: &mut World, oid: i32) {
    set(world, oid, ATTENDANCE_INDEX, 0);
    set(world, oid, ATTENDANCE_DATE, 0i64);
    set(world, oid, ATTENDANCE_LOOP_RESET, true);
}

/// `Player.getAttendanceDelay()`: the seconds left, floored at 0.
pub(crate) fn delay_secs(world: &World, oid: i32, now: i64) -> i32 {
    let until = world
        .objects
        .get_component::<Attendance>(&oid)
        .map_or(0, |a| a.delay_until);
    (((until - now) / 1000) as i32).max(0)
}

/// `getAttendanceInfo()`.
pub(crate) fn info_at(world: &mut World, oid: i32, now: i64) -> AttendanceInfo {
    if world.cfg.attendance.match_real_days {
        info_real_days(world, oid, now)
    } else {
        info_normal(world, oid, now)
    }
}

/// `getAttendanceInfoNormal`.
fn info_normal(world: &mut World, oid: i32, now: i64) -> AttendanceInfo {
    let (y, m, d, hour, minute, _) = civil_from_millis(now);
    let mut day = days_from_civil(y, m, d);
    if hour < 6 && minute < 30 {
        day -= 1;
    }
    let reset = day * MILLIS_PER_DAY + 6 * MILLIS_PER_HOUR + 30 * MILLIS_PER_MINUTE;
    let receive_date = get_long(world, oid, ATTENDANCE_DATE);
    let mut index = get_long(world, oid, ATTENDANCE_INDEX) as i32;
    let mut available = false;
    if reset > receive_date {
        if index >= world.data.attendance_rewards.count() {
            if world.cfg.attendance.rewards_loop {
                index = 0;
                reset_progress(world, oid);
                available = true;
            }
        } else {
            available = true;
        }
    }
    AttendanceInfo {
        index,
        available,
        missed: 0,
        cycle_day: index,
    }
}

/// `(year, month)` moved by `delta` months.
fn add_months(year: i64, month: i64, delta: i64) -> (i64, i64) {
    let total = year * 12 + (month - 1) + delta;
    (total.div_euclid(12), total.rem_euclid(12) + 1)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let (ny, nm) = add_months(year, month, 1);
    days_from_civil(ny, nm, 1) - days_from_civil(year, month, 1)
}

/// The real-days cycle's start (epoch ms): this month's
/// `AttendanceCycleStartDay` at midnight, a day past the month's end rolling
/// into the next (Java's lenient `Calendar`), or a month earlier when that is
/// still ahead, the day pinned to that month's length (`Calendar.add`).
pub(crate) fn cycle_start(start_day: i32, now: i64) -> i64 {
    let (y, m, _) = civil_from_days(now.div_euclid(MILLIS_PER_DAY));
    let days = days_from_civil(y, m, 1) + i64::from(start_day) - 1;
    if days * MILLIS_PER_DAY <= now {
        return days * MILLIS_PER_DAY;
    }
    let (y, m, d) = civil_from_days(days);
    let (py, pm) = add_months(y, m, -1);
    days_from_civil(py, pm, d.min(days_in_month(py, pm))) * MILLIS_PER_DAY
}

/// `getAttendanceInfoRealDays`.
fn info_real_days(world: &mut World, oid: i32, now: i64) -> AttendanceInfo {
    let count = world.data.attendance_rewards.count();
    let start = cycle_start(world.cfg.attendance.cycle_start_day, now);
    let cycle_day = ((now - start) / MILLIS_PER_DAY + 1).min(i64::from(count)) as i32;
    let mut index = get_long(world, oid, ATTENDANCE_INDEX) as i32;
    let last_free_claim = get_long(world, oid, ATTENDANCE_DATE);
    if last_free_claim < start {
        index = 0;
        reset_progress(world, oid);
    }
    if index >= cycle_day {
        return AttendanceInfo {
            index,
            available: false,
            missed: 0,
            cycle_day,
        };
    }
    let today_midnight = now.div_euclid(MILLIS_PER_DAY) * MILLIS_PER_DAY;
    let available = delay_secs(world, oid, now) == 0 && last_free_claim < today_midnight;
    let missed = if available {
        cycle_day - index - 1
    } else {
        cycle_day - index
    };
    AttendanceInfo {
        index,
        available,
        missed: missed.max(0),
        cycle_day,
    }
}

/// `setAttendanceInfo(index)`.
pub(crate) fn set_info_at(world: &mut World, oid: i32, index: i32, now: i64) {
    if world.cfg.attendance.match_real_days {
        set(world, oid, ATTENDANCE_INDEX, index);
        set(world, oid, ATTENDANCE_DATE, now);
        set(world, oid, ATTENDANCE_LOOP_RESET, false);
        return;
    }
    // The next 06:30, keeping the seconds and milliseconds.
    let (_, _, _, hour, _, _) = civil_from_millis(now);
    let day = now.div_euclid(MILLIS_PER_DAY) + i64::from(hour >= 6);
    let next = day * MILLIS_PER_DAY
        + 6 * MILLIS_PER_HOUR
        + 30 * MILLIS_PER_MINUTE
        + now.rem_euclid(MILLIS_PER_MINUTE);
    set(world, oid, ATTENDANCE_DATE, next);
    set(world, oid, ATTENDANCE_INDEX, index);
    set(world, oid, ATTENDANCE_LOOP_RESET, false);
}

/// `new ExVipAttendanceList(player)`, which reads the progress.
pub(crate) fn list_packet(world: &mut World, oid: i32, now: i64) -> Vec<u8> {
    let info = info_at(world, oid, now);
    let cfg = &world.cfg.attendance;
    let state = sp::AttendanceListState {
        lcoin_check: i32::from(cfg.lcoin_check),
        delay: delay_secs(world, oid, now),
        index: info.index,
        available: info.available,
        current_cycle_day: info.cycle_day,
        match_real_days: cfg.match_real_days,
        loop_reset: cfg.rewards_loop && get_bool(world, oid, ATTENDANCE_LOOP_RESET),
    };
    sp::ex_vip_attendance_list(world.data.attendance_rewards.rewards(), &state)
}

fn send_list(world: &mut World, oid: i32, now: i64) {
    let packet = list_packet(world, oid, now);
    helpers::send_to_player(world, oid, packet);
}

/// `EnterWorld`'s attendance block.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    on_enter_world_at(world, oid, commons::util::now_millis());
}

pub(crate) fn on_enter_world_at(world: &mut World, oid: i32, now: i64) {
    if !world.cfg.attendance.enabled {
        return;
    }
    let info = info_at(world, oid, now);
    let minutes = world.cfg.attendance.delay_minutes;
    // `timeInMinutes * 60 * 1000`, an int.
    let delay_ms = i64::from(minutes.wrapping_mul(60_000));
    let login_tick = world.tick;
    world.objects.add_components(
        &oid,
        Attendance {
            delay_until: if info.available { now + delay_ms } else { 0 },
            login_tick,
        },
    );
    // Java always schedules the notice; it does nothing unless the reward
    // was available at login.
    if info.available {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(delay_ms),
            ScheduledTask::AttendanceNotify {
                object_id: oid,
                login_tick,
                day: info.index + 1,
            },
        );
    }
    if world.cfg.attendance.popup_start {
        send_list(world, oid, now);
    }
    let items = sp::ex_vip_attendance_item_list(world.data.attendance_rewards.rewards());
    helpers::send_to_player(world, oid, items);
}

/// The reward-ready notice, for the login that armed it.
pub(crate) fn on_notify(world: &mut World, oid: i32, login_tick: u64, day: i32) {
    let armed = world
        .objects
        .get_component::<Attendance>(&oid)
        .is_some_and(|a| a.login_tick == login_tick);
    let Some(client_id) = armed
        .then(|| helpers::client_for_player(world, oid))
        .flatten()
    else {
        return;
    };
    let text = format!("Your attendance day {day} reward is ready.");
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_show_screen_message_styled(&text, 2, 7000, 0, true, true),
    );
    helpers::send_message(world, client_id, &text);
    helpers::send_message(
        world,
        client_id,
        "Click on General Menu -> Attendance Check.",
    );
    if world.cfg.attendance.popup_window {
        send_list(world, oid, commons::util::now_millis());
    }
    helpers::send_to_client(world, client_id, sp::ex_vip_attendance_notify());
}

/// `RequestVipAttendanceItemList`.
pub(crate) fn handle_item_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !world.cfg.attendance.enabled {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::DUE_TO_A_SYSTEM_ERROR_THE_ATTENDANCE_REWARD_CANNOT_BE_RECEIVED_PLEASE_TRY_AGAIN_LATER_BY_GOING_TO_MENU_ATTENDANCE_CHECK);
        return;
    }
    send_list(world, oid, commons::util::now_millis());
}

/// The check and reward requests' gates: on, then premium or VIP when
/// required.
fn passes_gates(world: &World, client_id: u32, oid: i32) -> bool {
    let cfg = &world.cfg.attendance;
    if !cfg.enabled {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::DUE_TO_A_SYSTEM_ERROR_THE_ATTENDANCE_REWARD_CANNOT_BE_RECEIVED_PLEASE_TRY_AGAIN_LATER_BY_GOING_TO_MENU_ATTENDANCE_CHECK);
        return false;
    }
    // Java's `if (premium-only && !premium) … else if (vip-only && tier <= 0)`
    // refuses on either.
    let too_low = (cfg.premium_only
        && !crate::game_loop::admin::premium::has_premium_status(world, oid))
        || (cfg.vip_only && crate::game_loop::character::vip::tier_of(world, oid) <= 0);
    if too_low {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_VIP_RANK_IS_TOO_LOW_TO_RECEIVE_THE_REWARD,
        );
        return false;
    }
    true
}

fn take_fee(world: &mut World, client_id: u32, oid: i32) -> bool {
    if inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, CHECK_FEE, true) {
        return true;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
    );
    false
}

/// `RequestVipAttendanceCheck`.
pub(crate) fn handle_check(world: &mut World, client_id: u32) {
    handle_check_at(world, client_id, commons::util::now_millis());
}

pub(crate) fn handle_check_at(world: &mut World, client_id: u32, now: i64) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !passes_gates(world, client_id, oid) {
        return;
    }
    if !world.cfg.attendance.match_real_days {
        if take_fee(world, client_id, oid) {
            helpers::send_to_client(world, client_id, sp::ex_vip_attendance_check(true));
        }
        return;
    }
    // `handleMissedDayPurchase`: the next missed day, for the fee.
    if delay_secs(world, oid, now) > 0 {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    let info = info_at(world, oid, now);
    if info.available {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    if info.missed <= 0 || !take_fee(world, client_id, oid) {
        return;
    }
    let day = info.index + 1;
    give_day(world, client_id, oid, day);
    set_info_at(world, oid, day, now);
    share_with_account(world, oid, day, now);
    helpers::send_to_client(world, client_id, sp::ex_vip_attendance_check(true));
    send_list(world, oid, now);
}

/// Day `day`'s reward (1-based), when there is one.
fn give_day(world: &mut World, client_id: u32, oid: i32, day: i32) {
    let Some(reward) = usize::try_from(day - 1)
        .ok()
        .and_then(|i| world.data.attendance_rewards.rewards().get(i).copied())
    else {
        return;
    };
    inventory::give_reward(world, client_id, oid, reward.item_id, reward.count);
}

/// With `AttendanceRewardsShareAccount`, every character of the account in
/// the world, this one too, takes the new progress and its list.
fn share_with_account(world: &mut World, oid: i32, index: i32, now: i64) {
    if !world.cfg.attendance.share_account
        || (world.cfg.offline_trade.disconnect_same_account
            && world.cfg.offline_play.disconnect_same_account)
    {
        return;
    }
    let Some(account) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let same: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .filter(|o| {
            world
                .objects
                .get_component::<Player>(o)
                .is_some_and(|p| p.account == account)
        })
        .collect();
    for other in same {
        set_info_at(world, other, index, now);
        send_list(world, other, now);
    }
}

/// `RequestVipAttendanceItemReward`: the day the client asks for.
pub(crate) fn handle_reward(world: &mut World, client_id: u32, body: &[u8]) {
    handle_reward_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_reward_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let Some(day) = PacketReader::new(body).read_u8() else {
        return;
    };
    // `readByte()`, signed.
    let day = i32::from(day as i8);
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !passes_gates(world, client_id, oid) {
        return;
    }
    let info = info_at(world, oid, now);
    if !info.available {
        helpers::send_message(
            world,
            client_id,
            "Calendar abuse detected. GM has been informed!",
        );
        tracing::warn!("Player {oid} has tried to abuse calendar system!");
        return;
    }
    let size = world.data.attendance_rewards.count();
    if world.cfg.attendance.match_real_days {
        // Only the first day not taken, whatever the client asked for.
        let first = info.index + 1;
        if first > 0 && first <= size {
            give_day(world, client_id, oid, first);
            set_info_at(world, oid, first, now);
            send_taken(world, client_id, first);
            share_with_account(world, oid, first, now);
        } else {
            tracing::warn!(
                "RequestVipAttendanceItemReward {oid}: Invalid attendance day in real-days mode: {first}"
            );
        }
        return;
    }
    if day > 0 && day <= size {
        // The days skipped before it come with it.
        for skipped in info.index + 1..day {
            give_day(world, client_id, oid, skipped);
        }
        give_day(world, client_id, oid, day);
        set_info_at(world, oid, day, now);
        send_taken(world, client_id, day);
        share_with_account(world, oid, day, now);
    } else {
        tracing::warn!("RequestVipAttendanceItemReward {oid}: Invalid attendance day: {day}");
    }
}

fn send_taken(world: &World, client_id: u32, day: i32) {
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::YOU_CAN_GET_S1_AS_A_VIP_REWARD_FOR_USING_PA_CLICK_ON_THE_REWARD_ICON,
        &[SmParam::Int(day)],
    );
    helpers::send_to_client(world, client_id, sp::ex_vip_attendance_reward());
}

/// `DailyResetManager.resetAttendanceRewards`: every `ATTENDANCE_DATE` goes,
/// the account's or the character's. Runs with the attendance off too.
pub(crate) fn on_daily_reset(world: &mut World) {
    let share = world.cfg.attendance.share_account;
    let _ = world.db.send(if share {
        crate::db::DbCommand::DeleteAccountVarForAll {
            var: ATTENDANCE_DATE.to_string(),
        }
    } else {
        crate::db::DbCommand::DeleteCharVarForAll {
            var: ATTENDANCE_DATE.to_string(),
        }
    });
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    for oid in players {
        if share {
            helpers::unset_account_var(world, oid, ATTENDANCE_DATE);
        } else {
            helpers::unset_player_var(world, oid, ATTENDANCE_DATE);
        }
    }
}
