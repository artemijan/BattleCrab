//! Java `PurgeRankingManager`: the purge ranking per category, read back from
//! `character_purge` every five minutes, and the Sunday mail rewards of each
//! category's top five.
//!
//! The ranking reads the table, so it only sees what the characters' stores
//! have written, as in Java. Java's first update runs as the manager loads;
//! here it runs once the global variables have arrived, since the weekly check
//! reads one.
//!
//! Java quirks kept:
//! - The first update checks the rewards before any ranking is loaded, so a
//!   Sunday start records the week's reward time and mails nobody.
//! - A rewarded character online loses the points of every category, not
//!   only the rewarded one, since its holders are cleared and the next store
//!   rewrites the table from them.
//! - A start on a 5-minute mark waits an hour for the next update.
//!
//! Sunday is UTC here.

use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::upkeep::global_vars;
use crate::model::components::player::PurgePoints;
use crate::model::mail::MailType;
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `GlobalVariablesManager.PURGE_REWARD_TIME`.
const PURGE_REWARD_TIME: &str = "PURGE_REWARD_TIME";
const CATEGORIES: std::ops::RangeInclusive<i32> = 1..=9;
const UPDATE_PERIOD_MS: i64 = 300_000;
const MILLIS_PER_MINUTE: i64 = 60_000;
/// A week, less twice the task's period.
const REWARD_INTERVAL_MS: i64 = 604_800_000 - 600_000;

/// The weekly reward item of a category.
fn reward_item(category: i32) -> Option<i32> {
    Some(match category {
        1 => 95460,
        2 => 95461,
        3 => 95462,
        4 => 95463,
        5 => 95464,
        6 => 95465,
        7 => 96724,
        8 => 97225,
        9 => 95466,
        _ => return None,
    })
}

/// Whether `now` falls on a Sunday. Epoch day 0 was a Thursday.
fn is_sunday(now: i64) -> bool {
    (now.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7) == 0
}

/// The constructor's delay to the first scheduled update: the minutes to the
/// next 5-minute mark, or an hour from one.
fn first_delay_ms(now: i64) -> i64 {
    let minute = now.div_euclid(MILLIS_PER_MINUTE).rem_euclid(60);
    let mut next = minute;
    while next % 5 != 0 {
        next += 1;
    }
    if next - minute > 0 {
        (next - minute) * MILLIS_PER_MINUTE
    } else {
        (next + 60 - minute) * MILLIS_PER_MINUTE
    }
}

/// The manager's start, once the global variables are in: one update now,
/// then the 5-minute cycle.
pub(crate) fn start(world: &mut World) {
    let now = commons::util::now_millis();
    update(world, now);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(first_delay_ms(now)),
        ScheduledTask::PurgeRankingUpdate,
    );
}

/// [`ScheduledTask::PurgeRankingUpdate`].
pub(crate) fn handle_update(world: &mut World) {
    update(world, commons::util::now_millis());
    world.scheduler.schedule(
        world.tick + ms_to_ticks(UPDATE_PERIOD_MS),
        ScheduledTask::PurgeRankingUpdate,
    );
}

/// `updateRankingFromDB`: the weekly rewards, then the reload.
pub(crate) fn update(world: &mut World, now: i64) {
    let last_rewards = global_vars::get_i64(world, PURGE_REWARD_TIME, 0);
    if is_sunday(now) && now - last_rewards > REWARD_INTERVAL_MS {
        global_vars::set(world, PURGE_REWARD_TIME, now);
        for category in CATEGORIES {
            give_rewards(world, category);
        }
    }
    // `_ranking.clear()` and the restore.
    world.purge_ranking.clear();
    let _ = world.db.send(DbCommand::LoadPurgeRanking);
}

fn give_rewards(world: &mut World, category: i32) {
    let Some(reward) = reward_item(category) else {
        return;
    };
    for (counter, (char_id, _, _)) in top5(world, category).into_iter().enumerate() {
        let subject = world.cfg.general.subjugation_topic_header.clone();
        let body = world.cfg.general.subjugation_topic_body.clone();
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            char_id,
            subject,
            body,
            MailType::PurgeReward,
            (reward, 5 - counter as i64),
        );
        let _ = world
            .db
            .send(DbCommand::DeletePurgeRow { char_id, category });
        if let Some(purge) = world.objects.get_component_mut::<PurgePoints>(&char_id) {
            purge.0.clear();
            helpers::send_to_player(world, char_id, sp::ex_subjugation_sidebar(0, 0, 0));
        }
    }
}

/// `DbEvent::PurgeRankingLoaded`.
pub(crate) fn on_loaded(world: &mut World, by_category: Vec<(i32, Vec<(i32, i32)>)>) {
    world.purge_ranking = by_category.into_iter().collect();
}

/// `getTop5`: the first five ranks as `(charId, name, points)`, by points.
pub(crate) fn top5(world: &World, category: i32) -> Vec<(i32, String, i32)> {
    let Some(ranked) = world.purge_ranking.get(&category) else {
        return Vec::new();
    };
    let mut top: Vec<(i32, String, i32)> = ranked
        .iter()
        .take(5)
        .map(|&(char_id, total)| {
            (
                char_id,
                crate::game_loop::mail::char_name_by_id(world, char_id),
                total,
            )
        })
        .collect();
    top.sort_by_key(|&(_, _, total)| std::cmp::Reverse(total));
    top
}

/// `getPlayerRating`: `(rank, points)`, `(0, 0)` when unranked.
pub(crate) fn player_rating(world: &World, category: i32, char_id: i32) -> (i32, i32) {
    world
        .purge_ranking
        .get(&category)
        .and_then(|ranked| {
            ranked
                .iter()
                .position(|&(id, _)| id == char_id)
                .map(|i| (i as i32 + 1, ranked[i].1))
        })
        .unwrap_or((0, 0))
}

/// `RequestSubjugationRanking`.
pub(crate) fn handle_ranking(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(category) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let top: Vec<(String, i32)> = top5(world, category)
        .into_iter()
        .map(|(_, name, points)| (name, points))
        .collect();
    let (rank, points) = player_rating(world, category, oid);
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_subjugation_ranking(&top, category, points, rank),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_update_waits_for_the_next_five_minute_mark() {
        let at = |minute: i64, second: i64| minute * MILLIS_PER_MINUTE + second * 1000;
        assert_eq!(first_delay_ms(at(12, 30)), 3 * MILLIS_PER_MINUTE);
        assert_eq!(first_delay_ms(at(59, 0)), MILLIS_PER_MINUTE);
        assert_eq!(first_delay_ms(at(10, 45)), 60 * MILLIS_PER_MINUTE);
    }

    #[test]
    fn sundays() {
        // 2026-11-01 was a Sunday.
        let day = 20_758 * MILLIS_PER_DAY;
        assert!(is_sunday(day));
        assert!(is_sunday(day + MILLIS_PER_DAY - 1));
        assert!(!is_sunday(day + MILLIS_PER_DAY));
        assert!(!is_sunday(day - 1));
    }
}
