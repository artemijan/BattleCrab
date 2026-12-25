//! The wall-clock daily reset (Java `managers/DailyResetManager.onReset`):
//! fired at 06:30 each day, it applies the Wednesday clan-leader transfers,
//! refills vitality (weekly-full on Wednesday, else the daily add), resets
//! recommends and world-chat points for online **and** offline characters,
//! fires `OnDailyReset` (the birthday mail), then reschedules itself 24 h out.
//!
//! On Wednesday it also resets the clan contribution and the clan mission
//! claim count; on the 1st, the Ceremony of Chaos.
//!
//! A reset missed while the server was down runs at boot
//! ([`catch_up_at_boot`]). The prime shop and attendance resets are left out:
//! both systems are off by config on this dist.
//!
//! The port computes 06:30 in **UTC** (not server-local like Java's `Calendar`),
//! so "Wednesday" here is UTC-Wednesday — consistent with the reco reset this
//! generalises.

use crate::game_loop::time::MILLIS_PER_DAY;
use crate::model::ticks::ms_to_ticks;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// 24 h between resets, in 100 ms ticks.
const DAILY_RESET_PERIOD: u64 = 864_000;
/// 06:30, as milliseconds past midnight.
const DAILY_RESET_MS_OF_DAY: i64 = (6 * 3600 + 30 * 60) * 1000;
/// UTC weekday of the weekly (full) vitality refill. Epoch day 0 (1970-01-01)
/// was a Thursday, so `(epoch_day + 4) % 7` yields 0=Sun..6=Sat; Wednesday = 3
/// (Java `Calendar.WEDNESDAY`).
const WEEKLY_VITALITY_WEEKDAY: i64 = 3;

/// Whether `now` (unix millis) falls on a UTC Wednesday.
fn is_weekly_reset_day(now: i64) -> bool {
    ((now / MILLIS_PER_DAY) + 4).rem_euclid(7) == WEEKLY_VITALITY_WEEKDAY
}

/// `ScheduledTask::DailyReset` → Java `DailyResetManager.onReset`: run each daily
/// sub-reset, then re-arm 24 h out.
pub(crate) fn handle_daily_reset(world: &mut World) {
    // Wednesday → clan-leader transfers + full vitality; any other day → the
    // daily vitality add (Java's `Calendar.DAY_OF_WEEK == WEDNESDAY` branch).
    run_reset(world, is_weekly_reset_day(commons::util::now_millis()));

    world
        .scheduler
        .schedule(world.tick + DAILY_RESET_PERIOD, ScheduledTask::DailyReset);
}

/// The sub-resets themselves, with the weekday decided by the caller — split
/// out so a test can run either branch without moving the wall clock.
pub(crate) fn run_reset(world: &mut World, weekly: bool) {
    // Java `onReset`'s first line: stamp the reset, which the boot catch-up
    // (`catch_up_at_boot`) reads back.
    super::global_vars::set(
        world,
        super::global_vars::DAILY_TASK_RESET,
        commons::util::now_millis(),
    );
    if weekly {
        clan_leader_apply(world);
    }
    crate::game_loop::character::vitality::reset_vitality(world, weekly);
    if weekly {
        crate::game_loop::clans::contribution::weekly_reset(world);
        crate::game_loop::clans::mission::weekly_reset(world);
    }
    reset_daily_skills(world);
    reset_daily_items(world);
    crate::game_loop::character::reco::reset_recommends(world);
    crate::game_loop::character::training_camp::on_daily_reset(world);
    reset_world_chat_points(world);
    reset_pc_lottery_ticket(world);
    reset_dandys_scroll(world);
    if is_first_of_month(commons::util::now_millis()) {
        crate::game_loop::events::ceremony_of_chaos::monthly_reset(world);
        forget_everywhere(
            world,
            crate::game_loop::events::ceremony_of_chaos::MARKS_VAR,
        );
    }
    // `OnDailyReset`, fired after the resets: `CharacterBirthday` is its one
    // listener here.
    super::birthday::check_birthdays(world);
}

/// Java `DailyResetManager.RESET_SKILLS`: Wondrous Cubic and its one-use
/// form, whose reuse lasts until the next reset.
const RESET_SKILLS: [i32; 2] = [2510, 22180];

/// Java `DailyResetManager.RESET_ITEMS`: the Balthus Knights supply box, which
/// `ExtractableItems` keeps rather than destroys.
pub(crate) const RESET_ITEMS: [i32; 1] = [47387];

/// Java `resetDailySkills`: the stored reuse rows, then every online player's
/// stamp (level 1's reuse key, as Java looks it up).
fn reset_daily_skills(world: &mut World) {
    let _ = world.db.send(crate::db::DbCommand::ResetDailySkillReuse {
        skill_ids: RESET_SKILLS.to_vec(),
    });
    let keys: Vec<i32> = RESET_SKILLS
        .iter()
        .filter_map(|&id| crate::game_loop::skills::skill_by_id(world, id, 1))
        .map(|s| s.reuse_key())
        .collect();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        if let Some(r) = world
            .objects
            .get_component_mut::<crate::model::components::skills::Reuses>(&oid)
        {
            for key in &keys {
                r.0.remove(key);
            }
        }
    }
}

/// Java `resetDailyItems`: the stored rows, then each online player's stamps
/// on those items, with a fresh item list for whoever had one.
fn reset_daily_items(world: &mut World) {
    use crate::model::components::skills::ItemReuses;
    let _ = world.db.send(crate::db::DbCommand::ResetDailyItemReuse {
        item_ids: RESET_ITEMS.to_vec(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        let held: Vec<i32> = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&oid)
            .map(|inv| {
                inv.items()
                    .iter()
                    .filter(|i| RESET_ITEMS.contains(&i.item_id))
                    .map(|i| i.object_id)
                    .collect()
            })
            .unwrap_or_default();
        if held.is_empty() {
            continue;
        }
        if let Some(r) = world.objects.get_component_mut::<ItemReuses>(&oid) {
            for item_oid in &held {
                r.0.remove(item_oid);
            }
        }
        crate::game_loop::character::inventory::send_inventory_item_list(world, oid);
    }
}

/// Java `DailyResetManager.resetWorldChatPoints`: zero every character's spent
/// world-chat quota — the offline population through one unfiltered UPDATE,
/// then the online one in memory, each with a fresh `ExWorldChatCnt`.
///
/// Gated on `WorldChatEnabled` as upstream, so with the channel off neither
/// half runs and no stored counter is disturbed.
///
/// **The reset clock and the quota message disagree, in Java too.** The
/// client's line reads "a new day starts every day at 18:30" while
/// `DailyResetManager` fires at 06:30. The string is the client's and the
/// schedule is the server's; the port keeps both rather than "fixing" either.
fn reset_world_chat_points(world: &mut World) {
    if !world.cfg.general.world_chat_enabled {
        return;
    }

    // Offline population (Java's single UPDATE).
    let _ = world.db.send(crate::db::DbCommand::ResetWorldChatPoints);

    // Online players: `setWorldChatUsed(0)` + `ExWorldChatCnt`. Java also calls
    // `getVariables().storeMe()`; here the memory-first autosave carries the
    // variable map with the rest of the character, so the in-memory write above
    // is the whole persistence story.
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::set_player_var_int(
            world,
            oid,
            crate::model::components::player::WORLD_CHAT_USED,
            0,
        );
        let left = crate::game_loop::social::chat::world_chat_points_left(world, oid);
        crate::game_loop::helpers::send_to_player(
            world,
            oid,
            crate::network::server_packets::ex_world_chat_cnt(left),
        );
    }
}

/// The Adventure Guildsman's "used his PC Café lottery ticket" character
/// variable.
pub(crate) const USED_PC_LOTTERY_TICKET: &str = "USED_PC_LOTTERY_TICKET";
/// Dandy's "gave his free scroll" character variable.
pub(crate) const GIVE_DANDI_SCROLL: &str = "GIVE_DANDI_SCROLL";

/// F141: the Adventure Guildsman's PC Café lottery ticket is one a day, as
/// its page says; Java never clears the flag.
fn reset_pc_lottery_ticket(world: &mut World) {
    forget_everywhere(world, USED_PC_LOTTERY_TICKET);
}

/// `DandysDragonWeapons.onDailyReset`: his free scroll is one a day.
fn reset_dandys_scroll(world: &mut World) {
    if world
        .long_time_events
        .is_event_period("DandysDragonWeapons")
    {
        forget_everywhere(world, GIVE_DANDI_SCROLL);
    }
}

/// Removes one variable of every character, online or not.
fn is_first_of_month(now: i64) -> bool {
    commons::util::civil_from_days(now.div_euclid(MILLIS_PER_DAY)).2 == 1
}

fn forget_everywhere(world: &mut World, var: &str) {
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteCharacterVariableEverywhere {
            var: var.to_string(),
        });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::unset_player_var(world, oid, var);
    }
}

/// Java `DailyResetManager.clanLeaderApply`: every clan carrying a pending
/// `new_leader_id` hands leadership over, provided the nominee is still a
/// member (Java `getClanMember(newLeaderId) == null → continue`, so a nominee
/// who left keeps the clan's stamp rather than clearing it — the transfer just
/// never fires).
///
/// This is the delivery half of the delegated transfer stamped by the village
/// master's `change_clan_leader` bypass; `clans::force_new_leader` is the port's
/// `Clan.setNewLeader`, so it also clears the stamp and persists the row.
fn clan_leader_apply(world: &mut World) {
    let pending: Vec<(i32, i32)> = world
        .clans
        .values()
        .filter(|c| c.new_leader_id != 0)
        .filter(|c| c.members.iter().any(|m| m.char_id == c.new_leader_id))
        .map(|c| (c.id, c.new_leader_id))
        .collect();
    let applied = pending.len();
    for (clan_id, new_leader) in pending {
        crate::game_loop::clans::force_new_leader(world, clan_id, new_leader);
    }
    if applied > 0 {
        tracing::info!("DailyResetManager: {applied} clan leader(s) have been updated.");
    }
}

/// Schedule the first `DailyReset` for the next 06:30 UTC (Java
/// `DailyResetManager`'s constructor). Called once at game-loop start; the
/// constructor's catch-up half is [`catch_up_at_boot`], which needs the boot
/// loads first.
pub(crate) fn schedule_initial_daily_reset(world: &mut World) {
    let now = commons::util::now_millis();
    let ms_of_day = now.rem_euclid(MILLIS_PER_DAY);
    let mut delay_ms = DAILY_RESET_MS_OF_DAY - ms_of_day;
    if delay_ms < 0 {
        delay_ms += MILLIS_PER_DAY;
    }
    let delay_ticks = ms_to_ticks(delay_ms);
    world
        .scheduler
        .schedule(world.tick + delay_ticks, ScheduledTask::DailyReset);
    // `scheduleAtFixedRate(this::onSave, 1800000, 1800000)`.
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailyResetSave,
    );
}

/// `onSave`'s period, 30 minutes.
const SAVE_PERIOD_MS: i64 = 1_800_000;

/// Java `DailyResetManager.onSave`: `GlobalVariablesManager.storeMe()` (the
/// port writes each variable as it is set, so there is nothing to flush) and,
/// during the competition period, `Olympiad.saveOlympiadStatus()`. Without
/// it the noble points earned since boot were written only at shutdown, so
/// a crash lost them.
pub(crate) fn handle_save(world: &mut World) {
    if world.olympiad.in_comp_period {
        crate::game_loop::olympiad::save_all(world);
        tracing::info!("Olympiad System: Data updated.");
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailyResetSave,
    );
}

/// The catch-up half of Java `DailyResetManager`'s constructor: when today's
/// 06:30 has passed and the stored `DAILY_TASK_RESET` stamp is not later than
/// it, the reset missed while the server was down runs now. Called once the
/// boot loads are in (the stamp comes with the global variables, the pending
/// leader transfers with the clans), before the login link opens, so no one
/// is online yet — as in Java, which builds the manager at the end of boot.
pub(crate) fn catch_up_at_boot(world: &mut World) {
    let now = commons::util::now_millis();
    let last = super::global_vars::get_i64(world, super::global_vars::DAILY_TASK_RESET, 0);
    if missed_reset(now, last) {
        tracing::info!("DailyResetManager: Daily task will run now.");
        run_reset(world, is_weekly_reset_day(now));
    }
}

/// `!(currentTime < currentResetTime || DAILY_TASK_RESET > currentResetTime)`,
/// with `currentResetTime` today's 06:30.
fn missed_reset(now: i64, last_reset: i64) -> bool {
    let today_reset = now - now.rem_euclid(MILLIS_PER_DAY) + DAILY_RESET_MS_OF_DAY;
    now >= today_reset && last_reset <= today_reset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wednesday_is_the_weekly_reset_day() {
        // 1970-01-07 was a Wednesday (epoch day 6).
        assert!(is_weekly_reset_day(6 * MILLIS_PER_DAY));
        // The surrounding days are not.
        assert!(!is_weekly_reset_day(5 * MILLIS_PER_DAY)); // Tue
        assert!(!is_weekly_reset_day(7 * MILLIS_PER_DAY)); // Thu
        // A modern Wednesday: 2024-01-03.
        assert!(is_weekly_reset_day(19725 * MILLIS_PER_DAY));
        assert!(!is_weekly_reset_day(19726 * MILLIS_PER_DAY));
    }

    /// Java's boot check: before today's 06:30 nothing runs; after it, a
    /// stamp at or before 06:30 (or none) means the reset was missed.
    #[test]
    fn a_reset_missed_while_down_is_caught_up() {
        let day = 19725 * MILLIS_PER_DAY;
        let reset = day + DAILY_RESET_MS_OF_DAY;
        assert!(!missed_reset(reset - 1, 0), "before 06:30: wait for it");
        assert!(missed_reset(reset + 60_000, 0), "never reset: run now");
        assert!(
            missed_reset(reset + 60_000, reset - MILLIS_PER_DAY),
            "yesterday's stamp: run now"
        );
        assert!(
            !missed_reset(reset + 60_000, reset + 1_000),
            "already reset today"
        );
    }
}
