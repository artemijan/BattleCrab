//! Port of `ClanDungeonRankingManager` and its window
//! (`RequestDungeonRankingMyInfo`, `RequestDungeonRankingList`).
//!
//! The manager starts at boot: it restores the `clan_dungeon_ranking` table
//! and arms the weekly reset. Each Monday at 00:00 it mails the top ten
//! their Clan Dungeon Ranking Rewards (99886), empties the table and arms the
//! next one.
//!
//! Points come from `scripts/clan_dungeon.rs`: 60 a minute to the leader of
//! a running dungeon's group.
//!
//! Java quirks kept:
//! - Every point added saves the whole ranking, one row per character.
//! - `getTopPlayers` collects the best entries into a plain `HashMap`, so the
//!   ranks, in the mail and in the window, follow the map's bucket order of
//!   the character ids rather than the points.
//! - The window shows the clan dungeon ranking whatever ranking id the
//!   client asks for, and echoes the id back.
//! - "My info" sends the rank as both the current and the previous one.
//!
//! Not kept:
//! - The reset is Monday 00:00 UTC, not server-local (the port keeps no time
//!   zone).
//! - Points tied in the top-ten cut are taken in `HashMap` order of the ids,
//!   standing in for the `ConcurrentHashMap` stream's.
//! - The window reads an offline character's class, race, level and clan as
//!   of boot or as of their first points (`CharInfoTable` caches them at
//!   first lookup in Java); an online one's are live, as in Java.

use std::collections::HashMap;

use crate::db::{ClanDungeonRankingRow, DbCommand};
use crate::game_loop::helpers;
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `CLAN_DUNGEON_RANKING_REWARD`.
pub(crate) const CLAN_DUNGEON_RANKING_REWARD: i32 = 99886;

/// What the window shows of a ranked character.
#[derive(Debug, Default, Clone, Copy)]
pub struct CharInfo {
    pub class_id: i32,
    pub race: i32,
    pub level: i32,
    pub clan_id: i32,
}

/// `ClanDungeonRankingManager`'s state.
#[derive(Debug, Default)]
pub struct ClanDungeonRanking {
    /// `_playerPoints`.
    pub points: HashMap<i32, i32>,
    /// The ranked characters' details, loaded with the table.
    pub info: HashMap<i32, CharInfo>,
}

/// The restored table.
pub(crate) fn on_ranking_loaded(world: &mut World, rows: Vec<ClanDungeonRankingRow>) {
    let d = &mut world.clan_dungeon;
    d.points.clear();
    d.info.clear();
    for r in rows {
        d.points.insert(r.char_id, r.points);
        d.info.insert(
            r.char_id,
            CharInfo {
                class_id: r.class_id,
                race: r.race,
                level: r.level,
                clan_id: r.clan_id,
            },
        );
    }
}

/// An online character's details now.
fn live_info(world: &World, player: i32) -> Option<CharInfo> {
    let p = helpers::player(world, player)?;
    Some(CharInfo {
        class_id: p.class_id,
        race: helpers::player_race(world, player).map_or(0, |r| r as i32),
        level: helpers::level_of(world, player).unwrap_or(0),
        clan_id: p.clan_id,
    })
}

/// `addPointsForPlayer`, then `saveDungeonRankingToDatabase`.
pub(crate) fn add_points_for_player(world: &mut World, player: i32, points: i32) {
    *world.clan_dungeon.points.entry(player).or_insert(0) += points;
    if let Some(info) = live_info(world, player) {
        world.clan_dungeon.info.insert(player, info);
    }
    let rows = world
        .clan_dungeon
        .points
        .iter()
        .map(|(&id, &p)| (id, p))
        .collect();
    let _ = world.db.send(DbCommand::SaveClanDungeonRanking { rows });
}

/// `getTopPlayers(count)`: the best `count` by points, in the order the
/// `HashMap` they are collected into iterates them.
pub(crate) fn top_players(world: &World, count: usize) -> Vec<(i32, i32)> {
    let points = &world.clan_dungeon.points;
    let mut ids = crate::data::pet_data::java_hash_order(points.keys().copied().collect());
    ids.sort_by_key(|id| std::cmp::Reverse(points[id]));
    ids.truncate(count);
    crate::data::pet_data::java_hash_insertion_order(ids)
        .into_iter()
        .map(|id| (id, points[&id]))
        .collect()
}

/// `getPlayerPoints`.
pub(crate) fn player_points(world: &World, player: i32) -> i32 {
    world.clan_dungeon.points.get(&player).copied().unwrap_or(0)
}

/// `getPlayerRank`: one more than the entries with more points.
pub(crate) fn player_rank(world: &World, player: i32) -> i32 {
    let mine = player_points(world, player);
    world
        .clan_dungeon
        .points
        .values()
        .filter(|&&p| p > mine)
        .count() as i32
        + 1
}

/// The manager's constructor, at boot: arm the weekly reset.
pub(crate) fn schedule_at_boot(world: &mut World, now: i64) {
    crate::game_loop::time::schedule_in_ms(
        world,
        crate::game_loop::time::next_monday_utc(now) - now,
        ScheduledTask::ClanDungeonMondayReset,
    );
}

/// The reward count for a 1-based rank (`rewardTopPlayersOnMonday`).
pub(crate) fn reward_for_rank(rank: usize) -> i64 {
    match rank {
        1 => 10,
        2 | 3 => 7,
        4 | 5 => 5,
        _ => 3,
    }
}

/// `rewardTopPlayersOnMonday`.
pub(crate) fn reward_top_players(world: &mut World) {
    for (i, (char_id, _)) in top_players(world, 10).into_iter().enumerate() {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            char_id,
            "Weekly Clan Dungeon Reward".to_string(),
            "Congratulations! Here are your rewards.".to_string(),
            crate::model::mail::MailType::Regular,
            (CLAN_DUNGEON_RANKING_REWARD, reward_for_rank(i + 1)),
        );
    }
}

/// The weekly task: reward, wipe, re-arm.
pub(crate) fn handle_monday_reset(world: &mut World) {
    reward_top_players(world);
    let _ = world.db.send(DbCommand::ClearClanDungeonRanking);
    world.clan_dungeon.points.clear();
    world.clan_dungeon.info.clear();
    schedule_at_boot(world, commons::util::now_millis());
    tracing::info!("MondayResetTask: Clan Dungeon reset.");
}

/// `RequestDungeonRankingMyInfo`.
pub(crate) fn handle_my_info(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some(ranking_id) = r.read_i32() else {
        return;
    };
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let points = player_points(world, player);
    let rank = if points > 0 {
        player_rank(world, player)
    } else {
        -1
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_inzone_ranking_my_info(ranking_id, points as i64, rank),
    );
}

/// `RequestDungeonRankingList`: the top 100.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(ranking_id), Some(scope), Some(season)) = (r.read_i32(), r.read_u8(), r.read_u8())
    else {
        return;
    };
    if helpers::player_of(world, client_id).is_none() {
        return;
    }
    let top = top_players(world, 100);
    let mut names = Vec::with_capacity(top.len());
    let mut infos = Vec::with_capacity(top.len());
    for &(char_id, _) in &top {
        names.push(crate::game_loop::mail::char_name_by_id(world, char_id));
        let info = live_info(world, char_id)
            .or_else(|| world.clan_dungeon.info.get(&char_id).copied())
            .unwrap_or_default();
        let clan = world
            .clans
            .get(&info.clan_id)
            .map(|c| (c.name.clone(), c.level))
            .unwrap_or_default();
        infos.push((info, clan));
    }
    let rows: Vec<sp::InzoneRankingRow> = top
        .iter()
        .zip(names.iter().zip(infos.iter()))
        .enumerate()
        .map(
            |(i, (&(_, score), (name, (info, clan))))| sp::InzoneRankingRow {
                name,
                class_id: info.class_id,
                race: info.race,
                level: info.level,
                clan_name: &clan.0,
                clan_level: clan.1,
                score: score as i64,
                rank: i as i32 + 1,
            },
        )
        .collect();
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_inzone_ranking_list(ranking_id, scope, season, &rows),
    );
}
