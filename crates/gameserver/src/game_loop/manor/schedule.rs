//! The manor period scheduler: `ModeTimes`, the boot mode, and the daily
//! Maintenance → Modifiable → Approved transitions.

// ---------------------------------------------------------------------------
// Period scheduler — port of `CastleManorManager`'s wall-clock mode machine.
// ---------------------------------------------------------------------------

use super::arm_autosave;
use super::persist::notify_leader;
use super::persist::save_after_action;
use super::persist::store_manor;
use super::settlement::charge_next_period;
use super::settlement::gate_next_period_on_treasury;
use super::settlement::owned_manor_castles;
use super::settlement::settle_closing_period;
use crate::game_loop::scheduler::ScheduledTask;
/// The five daily cutover times (from `General.ini`), pulled off config.
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::time::MILLIS_PER_HOUR;
use crate::game_loop::time::MILLIS_PER_MINUTE;
use crate::game_loop::world::World;
use data::model::manor::ManorMode;
use network::server_packets::sm_ids;
#[derive(Debug, Clone, Copy)]
pub(super) struct ModeTimes {
    pub(super) refresh_h: i32,
    pub(super) refresh_m: i32,
    pub(super) maintenance_m: i32,
    pub(super) approve_h: i32,
    pub(super) approve_m: i32,
}

pub(super) fn mode_times(world: &World) -> ModeTimes {
    let g = &world.cfg.general;
    ModeTimes {
        refresh_h: g.alt_manor_refresh_time,
        refresh_m: g.alt_manor_refresh_min,
        maintenance_m: g.alt_manor_maintenance_min,
        approve_h: g.alt_manor_approve_time,
        approve_m: g.alt_manor_approve_min,
    }
}

fn daily_millis(now_millis: i64, hour: i32, minute: i32) -> i64 {
    let day = now_millis.div_euclid(MILLIS_PER_DAY);
    day * MILLIS_PER_DAY + i64::from(hour) * MILLIS_PER_HOUR + i64::from(minute) * MILLIS_PER_MINUTE
}

/// Port of `CastleManorManager` init's wall-clock mode guess, as Java means it:
/// MAINTENANCE from the refresh time for `maintenance_m` minutes, MODIFIABLE
/// from then until the approve time, APPROVED from the approve time to the
/// refresh time.
///
/// Java's own test (`hour >= refreshTime && min >= maintenanceMin`) ignores the
/// hour in its minute half, so a boot at 21:03 guesses APPROVED and, with every
/// target rolled to tomorrow, stays approved until the next evening; and its
/// `min <= approveMin` makes a boot at 04:30 MODIFIABLE for a whole day. Both
/// are compared here as minutes of the day instead.
pub(super) fn boot_mode(now_millis: i64, t: ModeTimes) -> ManorMode {
    let day = now_millis.div_euclid(MILLIS_PER_DAY);
    let now = (now_millis - day * MILLIS_PER_DAY) / MILLIS_PER_MINUTE;
    let refresh = i64::from(t.refresh_h * 60 + t.refresh_m);
    let maintenance_end = refresh + i64::from(t.maintenance_m);
    let approve = i64::from(t.approve_h * 60 + t.approve_m);
    if (refresh..maintenance_end).contains(&now) {
        ManorMode::Maintenance
    } else if now >= maintenance_end || now < approve {
        ManorMode::Modifiable
    } else {
        ManorMode::Approved
    }
}

/// Port of `scheduleModeChange`'s next-change time for the *current* mode:
/// today's cutover for the mode, or tomorrow's once today's has passed (Java
/// applies that guard to all three modes).
pub(super) fn next_mode_change_millis(mode: ManorMode, now_millis: i64, t: ModeTimes) -> i64 {
    let at = match mode {
        ManorMode::Modifiable => daily_millis(now_millis, t.approve_h, t.approve_m),
        ManorMode::Maintenance => {
            daily_millis(now_millis, t.refresh_h, t.refresh_m + t.maintenance_m)
        }
        // APPROVED (and the DISABLED fallback, which is never scheduled).
        _ => daily_millis(now_millis, t.refresh_h, t.refresh_m),
    };
    if at < now_millis {
        at + MILLIS_PER_DAY
    } else {
        at
    }
}

/// Set the initial mode from the wall clock and arm the first change — the data
/// half of `CastleManorManager` init. When the manor is disabled the mode is
/// `DISABLED` and nothing is scheduled (Java's `else` branch). Called from the
/// `ManorLoaded` boot handler.
pub(crate) fn schedule_manor_at_boot(world: &mut World) {
    if !world.cfg.general.allow_manor {
        world.manor.set_mode(ManorMode::Disabled);
        return;
    }
    let now = commons::util::now_millis();
    let mode = boot_mode(now, mode_times(world));
    world.manor.set_mode(mode);
    arm_next_mode_change(world, now);
    // Java arms the autosave in the same `load()` that sets the mode, and only
    // when per-action saving is off.
    arm_autosave(world);
}

/// The wall-clock instant the current mode is scheduled to end — Java
/// `CastleManorManager._nextModeChange`, which it keeps as a field. The port
/// derives it instead, from the same function that arms the timer, so the two
/// cannot drift apart.
pub(crate) fn next_mode_change_at(world: &World, now_millis: i64) -> i64 {
    next_mode_change_millis(world.manor.mode(), now_millis, mode_times(world))
}

fn arm_next_mode_change(world: &mut World, now_millis: i64) {
    let at = next_mode_change_millis(world.manor.mode(), now_millis, mode_times(world));
    // Java: "Ensure delay is not negative (minimum 1 second)".
    crate::game_loop::time::schedule_in_ms(
        world,
        (at - now_millis).max(1000),
        ScheduledTask::ManorModeChange,
    );
}

/// Port of `CastleManorManager.changeMode` — advance the period, run the
/// settlement that rides on each transition, and re-arm the next change.
///
/// - **APPROVED → MAINTENANCE**: settle the closing period (crops bought get
///   paid into the owner's clan warehouse, unspent crop reservations go back to
///   the treasury), roll next → current, then gate the *new* next period on the
///   treasury covering it. Java `storeMe()`s afterwards; so does the port.
/// - **MAINTENANCE → MODIFIABLE**: tell each owner's online leader the manor
///   information was updated.
/// - **MODIFIABLE → APPROVED**: charge the next period's manor cost, or clear
///   the setup and warn the leader when it can't be afforded or the
///   warehouse has no room for its crops.
pub(crate) fn advance_manor_mode(world: &mut World) {
    let next_mode = match world.manor.mode() {
        ManorMode::Approved => {
            for castle_id in owned_manor_castles(world) {
                settle_closing_period(world, castle_id);
                world.manor.roll_period(castle_id);
                gate_next_period_on_treasury(world, castle_id);
                store_manor(world, castle_id);
            }
            ManorMode::Maintenance
        }
        ManorMode::Maintenance => {
            for castle_id in owned_manor_castles(world) {
                notify_leader(
                    world,
                    castle_id,
                    sm_ids::THE_MANOR_INFORMATION_HAS_BEEN_UPDATED,
                );
            }
            ManorMode::Modifiable
        }
        ManorMode::Modifiable => {
            for castle_id in owned_manor_castles(world) {
                charge_next_period(world, castle_id);
                // Java `storeMe()`s here only under `ALT_MANOR_SAVE_ALL_ACTIONS`.
                save_after_action(world, castle_id);
            }
            ManorMode::Approved
        }
        // A disabled manor never scheduled a change; nothing to do.
        ManorMode::Disabled => return,
    };
    world.manor.set_mode(next_mode);
    arm_next_mode_change(world, commons::util::now_millis());
}
