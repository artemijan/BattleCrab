//! Port of `LeonasDungeonManager` and the login half of the
//! `events/LeonasDungeonEvent` script (its NPC lives in
//! `scripts/long_time_events.rs`).
//!
//! The manager starts at boot whatever the event's dates: it restores the
//! `leonas_dungeon_ranking` table and arms the weekly reset. Each Monday at
//! 00:00 it mails the top 150 their packs, empties the table and arms the
//! next one.
//!
//! Points come from `scripts/leonas_dungeon.rs`: 60 a minute for everyone
//! inside a dungeon whose run has started.
//!
//! Java quirks kept:
//! - Every point added saves the whole ranking, one row per character.
//! - First place gets ten Dawn Lady's Packs, though Java's comment says one.
//! - Ties rank by character id; the reward rank counts every entry, while
//!   `getPlayerRank` (unused) would share a rank among ties.
//! - The login listener destroys items 97508 and 97509 at every login,
//!   inside the event period or not, and says nothing.
//!
//! Not kept:
//! - The reset is Monday 00:00 UTC, not server-local (the port keeps no time
//!   zone).
//! - The reward mail is a system mail, so it never shows in an outbox; Java's
//!   regular mail from sender -1 shows in no one's either.
//! - The ranking page shows a character's level as of boot (`CharInfoTable`
//!   caches it at first lookup in Java).

use std::collections::HashMap;

use crate::db::DbCommand;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Items the login listener destroys.
const LOGIN_DESTROYED: [i32; 2] = [97508, 97509];

/// `LeonasDungeonManager`'s state.
#[derive(Debug, Default)]
pub struct LeonasDungeon {
    /// `_playerPoints`.
    pub points: HashMap<i32, i32>,
    /// The ranked characters' levels, loaded with the table.
    pub levels: HashMap<i32, i32>,
}

/// The restored table.
pub(crate) fn on_ranking_loaded(world: &mut World, rows: Vec<(i32, i32, i32)>) {
    let d = &mut world.leonas_dungeon;
    d.points.clear();
    for (char_id, points, level) in rows {
        d.points.insert(char_id, points);
        d.levels.insert(char_id, level);
    }
}

/// `addPointsForPlayer`, then `saveDungeonRankingToDatabase`. A character
/// new to the ranking has its level taken now, for the ranking page.
pub(crate) fn add_points_for_player(world: &mut World, player: i32, points: i32) {
    *world.leonas_dungeon.points.entry(player).or_insert(0) += points;
    if !world.leonas_dungeon.levels.contains_key(&player) {
        let level = crate::game_loop::helpers::level_of(world, player).unwrap_or(0);
        world.leonas_dungeon.levels.insert(player, level);
    }
    let rows = world
        .leonas_dungeon
        .points
        .iter()
        .map(|(&id, &p)| (id, p))
        .collect();
    let _ = world.db.send(DbCommand::SaveLeonasRanking { rows });
}

/// The next Monday 00:00 UTC after `now` (`scheduleMondayReset`'s calendar).
/// 1970-01-01 was a Thursday, so Monday is epoch day 4 mod 7.
pub(crate) fn next_monday(now: i64) -> i64 {
    let day = now.div_euclid(MILLIS_PER_DAY);
    let mut monday = day - (day - 4).rem_euclid(7);
    if monday * MILLIS_PER_DAY < now {
        monday += 7;
    }
    monday * MILLIS_PER_DAY
}

/// The manager's constructor, at boot: arm the weekly reset.
pub(crate) fn schedule_at_boot(world: &mut World, now: i64) {
    crate::game_loop::time::schedule_in_ms(
        world,
        next_monday(now) - now,
        ScheduledTask::LeonasMondayReset,
    );
}

/// `getTopPlayers(count)`: points descending, then character id.
pub(crate) fn top_players(world: &World, count: usize) -> Vec<(i32, i32)> {
    let mut v: Vec<(i32, i32)> = world
        .leonas_dungeon
        .points
        .iter()
        .map(|(&id, &p)| (id, p))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(count);
    v
}

/// The weekly task: reward, wipe, re-arm.
pub(crate) fn handle_monday_reset(world: &mut World) {
    reward_top_players(world);
    let _ = world.db.send(DbCommand::ClearLeonasRanking);
    world.leonas_dungeon.points.clear();
    world.leonas_dungeon.levels.clear();
    tracing::info!("LeonasDungeonManager: Leona Dungeon reset");
    schedule_at_boot(world, commons::util::now_millis());
}

/// The pack for a 1-based rank (`rewardTopPlayersOnMonday`).
pub(crate) fn reward_for_rank(rank: usize) -> (i32, i64) {
    match rank {
        1 => (97366, 10),
        2 | 3 => (99849, 1),
        4..=10 => (99848, 1),
        11..=50 => (99847, 1),
        51..=100 => (99846, 1),
        _ => (99845, 1),
    }
}

/// `rewardTopPlayersOnMonday`.
pub(crate) fn reward_top_players(world: &mut World) {
    for (i, (char_id, _)) in top_players(world, 150).into_iter().enumerate() {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            char_id,
            "Weekly Leona Dungeon Reward".to_string(),
            "Congratulations! Here are your rewards.".to_string(),
            crate::model::mail::MailType::Regular,
            reward_for_rank(i + 1),
        );
    }
}

/// The script's login listener.
pub(crate) fn on_enter_world(world: &mut World, player: i32) {
    let Some(client_id) = world.clients.client_of_player(player) else {
        return;
    };
    for id in LOGIN_DESTROYED {
        let held = crate::game_loop::character::inventory::count_of(world, player, id);
        if held > 0 {
            crate::game_loop::character::inventory::destroy_item_by_item_id(
                world, client_id, player, id, held, false,
            );
        }
    }
}

/// The script's `showRanking` page: the top 20.
pub(crate) fn ranking_html(world: &World) -> String {
    let mut html = String::from(
        "<html><title>Leona's Dungeon Ranking</title><body><table border=0 cellpadding=0 cellspacing=0 width=290 height=355 background=\"L2UI_CT1.Windows_DF_TooltipBG\"><tr><td align=center><br><center><table border=0 cellpadding=0 cellspacing=0 width=270><tr><td><button value=\"Rank\" width=40 height=27 back=\"L2UI_CT1.ListCTRL_DF_Title_Down\" fore=\"L2UI_CT1.ListCTRL_DF_Title\"/></td><td><button value=\"Player Name\" width=100 height=27 back=\"L2UI_CT1.ListCTRL_DF_Title_Down\" fore=\"L2UI_CT1.ListCTRL_DF_Title\"/></td><td><button value=\"Level\" width=40 height=27 back=\"L2UI_CT1.ListCTRL_DF_Title_Down\" fore=\"L2UI_CT1.ListCTRL_DF_Title\"/></td><td><button value=\"Score\" width=100 height=27 back=\"L2UI_CT1.ListCTRL_DF_Title_Down\" fore=\"L2UI_CT1.ListCTRL_DF_Title\"/></td></tr></table><table border=0 cellspacing=0 cellpadding=0 height=24 width=270>",
    );
    for (i, (char_id, score)) in top_players(world, 20).into_iter().enumerate() {
        let name = crate::game_loop::mail::char_name_by_id(world, char_id);
        let level = world
            .leonas_dungeon
            .levels
            .get(&char_id)
            .copied()
            .unwrap_or(0);
        html.push_str(&format!(
            "<tr><td FIXWIDTH=40 align=center>{}</td><td FIXWIDTH=100 align=center>{name}</td><td FIXWIDTH=40 align=center>{level}</td><td FIXWIDTH=100 align=center>{score}</td></tr>",
            i + 1
        ));
    }
    html.push_str("</table></center></td></tr></table></center></body></html>");
    html
}
