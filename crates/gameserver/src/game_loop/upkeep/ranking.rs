//! Java `RankManager`: the character ranking, read from `characters` when
//! the server starts and every 30 minutes after, and the ranking window's
//! character tabs (`RequestRankingCharInfo`, `RequestRankingCharRankers`,
//! `RequestRankingCharHistory`) with `RankingHistory`, the last seven days'
//! rank and exp kept for each character.
//!
//! The ranking takes characters of access level 0 above level 39 seen in the
//! 30 days before the server started, by exp then online time, the first
//! 500; each has its place among its race's and its base class's 500.
//!
//! Java quirks kept:
//! - The 30 days count back from the server's start, not from the update.
//! - The snapshot list is the main list itself, so every rank change the
//!   window shows is nil.
//! - The window's lists write every ranked character past the count they
//!   announce (150 for the top, 100 for a race's or a class's).
//! - Around the requester, the count is one short past the tenth place, and
//!   the server tab gives every row the requester's own snapshot ranks.
//! - The friends tab counts the requester whether ranked or not; with no
//!   friends, an unranked requester's row has no snapshot ranks.
//! - The history is stored with every character store, and its first read
//!   stores it again; it is read again only after the autosave interval.
//!
//! Not kept: ties past the online time go to the lower character id, where
//! MySQL leaves them unordered; `OlympiadHideNames` (false on this dist) does
//! not hide an olympiad fighter's crown.

use crate::db::{CharRankRow, DbCommand};
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::ranking::{RankedChar, RankingHistoryCache};
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `RankManager.TIME_LIMIT`, 30 days.
const TIME_LIMIT_MS: i64 = 2_592_000_000;
const UPDATE_PERIOD_MS: i64 = 1_800_000;
/// `RankingHistory.NUM_HISTORY_DAYS`.
const HISTORY_DAYS: i32 = 7;
const MILLIS_PER_DAY: i64 = 86_400_000;

/// The manager's start, once the clans are in: an update now and every 30
/// minutes.
pub(crate) fn start(world: &mut World) {
    world.char_ranking.since = commons::util::now_millis() - TIME_LIMIT_MS;
    handle_update(world);
}

/// `RankManager.update`.
pub(crate) fn handle_update(world: &mut World) {
    let _ = world.db.send(DbCommand::LoadCharacterRanking {
        since: world.char_ranking.since,
    });
    world.scheduler.schedule(
        world.tick + ms_to_ticks(UPDATE_PERIOD_MS),
        ScheduledTask::CharRankingUpdate,
    );
}

/// The update's rows in: the clans' names as they are now.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<CharRankRow>) {
    let list = rows
        .into_iter()
        .map(|r| RankedChar {
            clan_name: world
                .clans
                .get(&r.clan_id)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
            char_id: r.char_id,
            name: r.name,
            level: r.level,
            class_id: r.class_id,
            race: r.race,
            race_rank: r.race_rank,
            class_rank: r.class_rank,
        })
        .collect();
    world.char_ranking.set(list);
}

/// `RankingHistory.store`: today's rank and exp.
pub(crate) fn store_history(world: &World, char_id: i32, exp: i64, now: i64) {
    let today = (now / MILLIS_PER_DAY) as i32;
    let _ = world.db.send(DbCommand::StoreRankingHistory {
        char_id,
        day: today,
        ranking: world.char_ranking.global_rank(char_id),
        exp,
        oldest_day: today - HISTORY_DAYS + 1,
    });
}

/// `RequestRankingCharInfo`.
pub(crate) fn handle_char_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_ranking_char_info(&world.char_ranking.list, oid),
    );
}

/// `RequestRankingCharRankers`.
pub(crate) fn handle_char_rankers(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(group), Some(scope), Some(race), Some(class)) =
        (r.read_u8(), r.read_u8(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return;
    };
    let me = sp::RankRequester {
        char_id: oid,
        name: p.name.clone(),
        clan_name: world.clans.get(&p.clan_id).map(|c| c.name.clone()),
        class_id: p.class_id,
        base_class: p.base_class_id,
        base_level: if p.class_index == 0 {
            p.level
        } else {
            p.base_level
        },
        race: p.race,
        friends: world
            .objects
            .get_component::<crate::model::components::social::Friends>(&oid)
            .map(|f| f.0.iter().map(|f| f.char_id).collect())
            .unwrap_or_default(),
    };
    let pkt = sp::ex_ranking_char_rankers(
        &world.char_ranking.list,
        &me,
        world.login.server_id.unwrap_or_default(),
        group,
        scope,
        race,
        class,
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestRankingCharHistory`: the cached rows, or a read of them once the
/// cache has run out (stored first on the very first read).
pub(crate) fn handle_char_history(world: &mut World, client_id: u32) {
    handle_char_history_at(world, client_id, commons::util::now_millis());
}

pub(crate) fn handle_char_history_at(world: &mut World, client_id: u32, now: i64) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let cache = world
        .objects
        .get_component::<RankingHistoryCache>(&oid)
        .cloned()
        .unwrap_or_default();
    if now <= cache.next_update {
        helpers::send_to_client(world, client_id, sp::ex_ranking_char_history(&cache.rows));
        return;
    }
    if cache.next_update == 0 {
        let exp = world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.exp);
        store_history(world, oid, exp, now);
    }
    let interval_ms = world.cfg.character.character_data_store_interval_ticks as i64 * 100;
    let next = RankingHistoryCache {
        next_update: now + interval_ms,
        rows: Vec::new(),
    };
    if world.objects.has_component::<RankingHistoryCache>(&oid) {
        if let Some(c) = world.objects.get_component_mut::<RankingHistoryCache>(&oid) {
            *c = next;
        }
    } else {
        world.objects.add_components(&oid, next);
    }
    let _ = world.db.send(DbCommand::LoadRankingHistory {
        client_id,
        char_id: oid,
    });
}

/// The history read back: kept and sent.
pub(crate) fn on_history_loaded(
    world: &mut World,
    client_id: u32,
    char_id: i32,
    rows: Vec<(i32, i32, i64)>,
) {
    if world.player_oid(client_id) != Some(char_id) {
        return;
    }
    if let Some(c) = world
        .objects
        .get_component_mut::<RankingHistoryCache>(&char_id)
    {
        c.rows = rows.clone();
    }
    helpers::send_to_client(world, client_id, sp::ex_ranking_char_history(&rows));
}
