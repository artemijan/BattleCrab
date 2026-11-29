//! The wall-clock daily reset (Java `managers/DailyResetManager.onReset`):
//! fired at 06:30 each day, it applies the Wednesday clan-leader transfers,
//! refills vitality (weekly-full on Wednesday, else the daily add), resets
//! recommends and world-chat points for online **and** offline characters,
//! fires `OnDailyReset` (the birthday mail), then reschedules itself 24 h out.
//!
//! Not ported yet, because its system is not: the Monster Arena weekly
//! reset.
//!
//! The port computes 06:30 in **UTC** (not server-local like Java's `Calendar`),
//! so "Wednesday" here is UTC-Wednesday — consistent with the reco reset this
//! generalises.

use crate::game_loop::time::MILLIS_PER_DAY;
use crate::scheduler::ScheduledTask;
use crate::scheduler::ms_to_ticks;
use crate::world::World;

/// Java `RESET_SKILLS`: Hero's Wondrous Cubic, whose reuse ends each day.
const RESET_SKILLS: [i32; 1] = [39199];
/// Java `RESET_ITEMS`: the Balthus Knights' Supply Box, whose reuse ends each
/// day and which `ExtractableItems` opens without spending.
pub(crate) const RESET_ITEMS: [i32; 1] = [49782];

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

/// Whether `now` falls on the 1st of a UTC month (Java's
/// `DAY_OF_MONTH == 1`, the monthly limit shop reset).
fn is_monthly_reset_day(now: i64) -> bool {
    commons::util::civil_from_days(now / MILLIS_PER_DAY).2 == 1
}

/// `ScheduledTask::DailyReset` → Java `DailyResetManager.onReset`: run each daily
/// sub-reset, then re-arm 24 h out.
pub(crate) fn handle_daily_reset(world: &mut World) {
    // Wednesday → clan-leader transfers + full vitality; any other day → the
    // daily vitality add (Java's `Calendar.DAY_OF_WEEK == WEDNESDAY` branch).
    let now = commons::util::now_millis();
    run_reset(world, is_weekly_reset_day(now), is_monthly_reset_day(now));

    world
        .scheduler
        .schedule(world.tick + DAILY_RESET_PERIOD, ScheduledTask::DailyReset);
}

/// The sub-resets themselves, with the weekday and the month's first day
/// decided by the caller — split out so a test can run either branch without
/// moving the wall clock.
pub(crate) fn run_reset(world: &mut World, weekly: bool, monthly: bool) {
    // Java `onReset`'s first line: stamp the reset. Salvation's boot catch-up
    // reads it back; the port does not have that catch-up yet (see
    // `schedule_initial_daily_reset`).
    super::global_vars::set(
        world,
        super::global_vars::DAILY_TASK_RESET,
        commons::util::now_millis(),
    );
    if weekly {
        clan_leader_apply(world);
        crate::game_loop::space::timed_hunting::reset(world, true);
        crate::game_loop::commerce::store_review::reset(world);
        crate::game_loop::commerce::limit_shop::reset(
            world,
            crate::game_loop::commerce::limit_shop::LCOIN_SHOP_PRODUCT_WEEKLY_COUNT,
        );
    }
    crate::game_loop::character::vitality::reset_vitality(world, weekly);
    crate::game_loop::character::hunt_pass::on_daily_reset(
        world,
        commons::util::civil_from_millis(commons::util::now_millis()).2,
    );
    if monthly {
        crate::game_loop::commerce::limit_shop::reset(
            world,
            crate::game_loop::commerce::limit_shop::LCOIN_SHOP_PRODUCT_MONTHLY_COUNT,
        );
    }
    crate::game_loop::character::reco::reset_recommends(world);
    // `CrossEvent`'s `ON_DAILY_RESET` listener.
    crate::game_loop::events::cross_event::on_daily_reset(world);
    crate::game_loop::character::training_camp::on_daily_reset(world);
    reset_world_chat_points(world);
    // `resetClanBonus`, first of the daily tasks, then the contribution list
    // and the donation points.
    crate::game_loop::clans::reward::reset_clan_bonus(world);
    crate::game_loop::clans::pledge_donation::reset_weekly_contributions(world);
    crate::game_loop::clans::pledge_donation::reset_donation_points(world);
    crate::game_loop::character::henna::reset_daily_henna_pattern(world);
    crate::game_loop::character::sp_extract::reset_daily(world);
    reset_daily_skills(world);
    reset_daily_items(world);
    crate::game_loop::space::timed_hunting::reset(world, false);
    crate::game_loop::character::daily_missions::reset(world);
    crate::game_loop::commerce::prime_shop::reset_daily(world);
    crate::game_loop::commerce::limit_shop::reset(
        world,
        crate::game_loop::commerce::limit_shop::LCOIN_SHOP_PRODUCT_DAILY_COUNT,
    );
    // `resetAttendanceRewards`, just before `resetVip`.
    crate::game_loop::character::attendance::on_daily_reset(world);
    crate::game_loop::character::vip::on_daily_reset(world);
    crate::game_loop::combat::death::payment::reset(world);
    crate::game_loop::space::timed_hunting::check_week_swap(world);
    // `OnDailyReset`, fired after the resets: `CharacterBirthday`, Yand and
    // ContinuedRaid listen to it here.
    super::birthday::check_birthdays(world);
    crate::scripts::yand::on_daily_reset(world);
    crate::scripts::long_time_events::continued_raid_daily_reset(world);
}

/// Java `resetDailySkills`: the stored rows, then each online player's live
/// reuse of the skill's level 1 ("no known need for more levels"). No packet.
fn reset_daily_skills(world: &mut World) {
    use crate::model::components::skills::Reuses;
    for skill_id in RESET_SKILLS {
        let _ = world
            .db
            .send(crate::db::DbCommand::DeleteSkillSaveForAll { skill_id });
    }
    for skill_id in RESET_SKILLS {
        let Some(key) = world
            .data
            .skill_data
            .get(skill_id, 1)
            .map(|s| s.reuse_key())
        else {
            continue;
        };
        let tick = world.tick;
        let online: Vec<i32> = world.in_game_player_oids().collect();
        for oid in online {
            if let Some(r) = world.objects.get_component_mut::<Reuses>(&oid)
                && r.0.get(&key).is_some_and(|r| r.until_tick > tick)
            {
                r.0.remove(&key);
            }
        }
    }
    tracing::info!("Daily skill reuse cleaned.");
}

/// Java `resetDailyItems`: the stored rows, then every online player's
/// stamps on each carried copy. Carrying one is enough for the item list to
/// be resent, stamped or not.
fn reset_daily_items(world: &mut World) {
    use crate::model::components::skills::ItemReuses;
    use crate::model::inventory::Inventory;
    for item_id in RESET_ITEMS {
        let _ = world
            .db
            .send(crate::db::DbCommand::DeleteItemReuseForAll { item_id });
    }
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        let carried: Vec<i32> = world
            .objects
            .get_component::<Inventory>(&oid)
            .map(|inv| {
                inv.items()
                    .iter()
                    .filter(|i| RESET_ITEMS.contains(&i.item_id))
                    .map(|i| i.object_id)
                    .collect()
            })
            .unwrap_or_default();
        if carried.is_empty() {
            continue;
        }
        if let Some(m) = world.objects.get_component_mut::<ItemReuses>(&oid) {
            for item_oid in &carried {
                m.0.remove(item_oid);
            }
        }
        crate::game_loop::character::inventory::send_inventory_item_list(world, oid);
    }
    tracing::info!("Daily item reuse cleaned.");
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

/// Java `DailyResetManager.clanLeaderApply`: every clan carrying a pending
/// `new_leader_id` hands leadership over, provided the nominee is still a
/// member (Java `getClanMember(newLeaderId) == null → continue`, so a nominee
/// who left keeps the clan's stamp rather than clearing it — the transfer just
/// never fires).
///
/// This is the delivery half of the delegated transfer stamped by the village
/// master's `change_clan_leader` bypass; `clans::set_new_leader` is the port's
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
        crate::game_loop::clans::set_new_leader(world, clan_id, new_leader);
    }
    if applied > 0 {
        tracing::info!("DailyResetManager: {applied} clan leader(s) have been updated.");
    }
}

/// Schedule the first `DailyReset` for the next 06:30 UTC (Java
/// `DailyResetManager`'s constructor). Called once at game-loop start.
///
/// **Gap:** Salvation also runs `onReset()` at boot when today's 06:30 has
/// passed and the stored `DAILY_TASK_RESET` stamp is older than it, so a reset
/// missed while the server was down is caught up. The port does not, yet:
/// the stamp and the clans arrive from the DB after this runs. A missed
/// reset waits for the next 06:30.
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
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailySave,
    );
}

/// `onSave`'s period: 30 minutes.
const SAVE_PERIOD_MS: i64 = 1_800_000;

/// `DailyResetManager.onSave`, every 30 minutes: the black coupons, the
/// revenge history, under `DBLazy` the world exchange, and the mable game.
/// The global variables are written as they change here. Not yet: the
/// olympiad status during a competition period.
pub(crate) fn handle_save(world: &mut World) {
    crate::game_loop::events::black_coupon::store_me(world);
    crate::game_loop::character::revenge::store_me(world);
    crate::game_loop::commerce::world_exchange::store_me(world);
    crate::game_loop::character::mable_game::save(world);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailySave,
    );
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
}
