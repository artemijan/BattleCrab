//! The ranking window: `serverpackets/ranking`.
//!
//! Java's snapshot list is the main list itself, so every "snapshot" rank
//! below is the current one, read back the way Java finds it.

use super::{ex, opcodes};
use crate::model::ranking::{PvpRanked, RankedChar, RankedClan};
use commons::network::PacketWriter;

/// The requester, as `ExRankingCharRankers` reads it off the player.
#[derive(Debug, Clone, Default)]
pub struct RankRequester {
    pub char_id: i32,
    pub name: String,
    /// The clan's name, `None` without a clan.
    pub clan_name: Option<String>,
    /// `getPlayerClass().getId()`.
    pub class_id: i32,
    pub base_class: i32,
    pub base_level: i32,
    pub race: i32,
    /// The friend list's character ids.
    pub friends: Vec<i32>,
}

/// `ExRankingCharInfo` (0xFE:0x231): the player's server, race and class
/// rank, then the snapshot's.
pub fn ex_ranking_char_info(list: &[RankedChar], char_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RANKING_CHAR_INFO);
    if let Some((i, c)) = list.iter().enumerate().find(|(_, c)| c.char_id == char_id) {
        let rank = i as i32 + 1;
        w.write_i32(rank);
        w.write_i32(c.race_rank);
        w.write_i32(c.class_rank);
        // The snapshot entry, the same one.
        w.write_i32(rank);
        w.write_i32(c.class_rank);
        w.write_i32(c.class_rank);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        return w.into_bytes();
    }
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.into_bytes()
}

fn write_ranker(w: &mut PacketWriter, c: &RankedChar, server_id: i32) {
    w.write_sized_string(&c.name);
    w.write_sized_string(&c.clan_name);
    w.write_i32(server_id);
    w.write_i32(c.level);
    w.write_i32(c.class_id);
    w.write_i32(c.race);
}

/// The snapshot's `(server rank, race rank, class rank)` of `c`.
fn write_snapshot(w: &mut PacketWriter, list: &[RankedChar], c: &RankedChar) {
    if let Some(i) = list.iter().position(|s| s.char_id == c.char_id) {
        w.write_i32(i as i32 + 1);
        w.write_i32(list[i].race_rank);
        w.write_i32(list[i].class_rank);
    }
}

/// The "personal" scopes' window: ten above and ten below the requester in
/// `sub` (1-based `place`), Java's count included.
fn window(sub_len: usize, place: usize) -> (usize, usize, i32) {
    let first = if place > 10 { place - 9 } else { 1 };
    let last = if sub_len >= place + 10 {
        place + 10
    } else {
        sub_len
    };
    let count = if first == 1 { last } else { last - first };
    (first, last, count as i32)
}

/// `ExRankingCharRankers` (0xFE:0x233): a tab of the ranking window.
/// `group`: 0 all, 1 race, 2 clan, 3 friends, 4 class; `scope`: 0 the top,
/// else around the requester. `race` and `class` are the client's choice for
/// the top of a race or a class.
pub fn ex_ranking_char_rankers(
    list: &[RankedChar],
    me: &RankRequester,
    server_id: i32,
    group: u8,
    scope: u8,
    race: i32,
    class: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RANKING_CHAR_RANKERS);
    w.write_u8(group);
    w.write_u8(scope);
    w.write_i32(race);
    w.write_i32(me.class_id);
    if list.is_empty() {
        w.write_i32(0);
        return w.into_bytes();
    }
    match group {
        0 if scope == 0 => {
            // The count stops at 150; the list does not.
            w.write_i32(list.len().min(150) as i32);
            for (i, c) in list.iter().enumerate() {
                write_ranker(&mut w, c, server_id);
                w.write_i32(i as i32 + 1);
                write_snapshot(&mut w, list, c);
            }
        }
        0 => match list.iter().position(|c| c.char_id == me.char_id) {
            Some(i) => {
                let (first, last, count) = window(list.len(), i + 1);
                w.write_i32(count);
                for place in first..=last {
                    write_ranker(&mut w, &list[place - 1], server_id);
                    w.write_i32(place as i32);
                    // Java looks up the requester's snapshot, not the row's.
                    write_snapshot(&mut w, list, &list[i]);
                }
            }
            None => w.write_i32(0),
        },
        1 | 4 if scope == 0 => {
            let keep = |c: &RankedChar| {
                if group == 1 {
                    c.race == race
                } else {
                    c.class_id == class
                }
            };
            let sub: Vec<&RankedChar> = list.iter().filter(|c| keep(c)).collect();
            // The count stops at 100; the list does not.
            w.write_i32(sub.len().min(100) as i32);
            for (i, c) in sub.iter().enumerate() {
                write_ranker(&mut w, c, server_id);
                w.write_i32(i as i32 + 1);
                // The snapshot's place in the same subset.
                w.write_i32(i as i32 + 1);
                w.write_i32(c.race_rank);
                w.write_i32(c.class_rank);
            }
        }
        1 | 4 => {
            let keep = |c: &RankedChar| {
                if group == 1 {
                    c.race == me.race
                } else {
                    c.class_id == me.base_class
                }
            };
            let sub: Vec<&RankedChar> = list.iter().filter(|c| keep(c)).collect();
            match sub.iter().position(|c| c.char_id == me.char_id) {
                Some(i) => {
                    let (first, last, count) = window(sub.len(), i + 1);
                    w.write_i32(count);
                    for place in first..=last {
                        write_ranker(&mut w, sub[place - 1], server_id);
                        for _ in 0..4 {
                            w.write_i32(place as i32);
                        }
                    }
                }
                None => w.write_i32(0),
            }
        }
        2 => match &me.clan_name {
            Some(clan) => {
                let sub: Vec<&RankedChar> = list.iter().filter(|c| &c.clan_name == clan).collect();
                w.write_i32(sub.len() as i32);
                for (i, c) in sub.iter().enumerate() {
                    write_ranker(&mut w, c, server_id);
                    w.write_i32(i as i32 + 1);
                    write_snapshot(&mut w, list, c);
                }
            }
            None => w.write_i32(0),
        },
        3 if !me.friends.is_empty() => {
            // One for the requester, ranked or not, and one per ranked
            // friend.
            let ranked_friends = list
                .iter()
                .filter(|c| me.friends.contains(&c.char_id))
                .count();
            w.write_i32(1 + ranked_friends as i32);
            for (i, c) in list.iter().enumerate() {
                if c.char_id == me.char_id || me.friends.contains(&c.char_id) {
                    write_ranker(&mut w, c, server_id);
                    w.write_i32(i as i32 + 1);
                    write_snapshot(&mut w, list, c);
                }
            }
        }
        3 => {
            w.write_i32(1);
            w.write_sized_string(&me.name);
            w.write_sized_string(me.clan_name.as_deref().unwrap_or(""));
            w.write_i32(server_id);
            w.write_i32(me.base_level);
            w.write_i32(me.base_class);
            w.write_i32(me.race);
            w.write_i32(1);
            if let Some(c) = list.iter().find(|c| c.char_id == me.char_id) {
                write_snapshot(&mut w, list, c);
            }
        }
        _ => {}
    }
    w.into_bytes()
}

/// `ExRankingBuffZoneNpcInfo` (0xFE:0x234): the seconds left before the
/// server's first may summon the buff zone NPC again, 0 when it may.
pub fn ex_ranking_buff_zone_npc_info(reuse_secs: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_INFO);
    w.write_i32(reuse_secs);
    w.into_bytes()
}

/// `ExRankingCharHistory` (0xFE:0x232): the last days' `(day, rank, exp)`,
/// the day as the end of that day in epoch seconds.
pub fn ex_ranking_char_history(rows: &[(i32, i32, i64)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RANKING_CHAR_HISTORY);
    w.write_i32(rows.len() as i32);
    if rows.is_empty() {
        w.write_u8(0);
        w.write_u8(0);
        w.write_u8(0);
    }
    for &(day, rank, exp) in rows {
        w.write_i32(((i64::from(day) * 86_400_000 + 86_400_000) / 1000) as i32);
        w.write_i32(rank);
        w.write_i64(exp);
    }
    w.into_bytes()
}

/// Java's `Race` enum has 32 values; a larger race throws.
const RACES: i32 = 32;

/// The ±10 window `writeScopeData` takes around index `i`:
/// `subList(max(0, i - 10), min(size, i + 10))`.
fn around<T>(list: &[T], i: usize) -> &[T] {
    &list[i.saturating_sub(10)..list.len().min(i + 10)]
}

/// `ExPvpRankingList` (0xFE:0x27A): a tab of the PvP ranking. `tab`: 0
/// all, 1 race, 2 class, 3 clan, 4 friends; `kind`: 0 the top, else around
/// the requester; `race` the client's race for the race tab. `None` where
/// Java throws writing it (a tab past 4, a race past Java's enum), and
/// nothing is sent.
pub fn ex_pvp_ranking_list(
    list: &[PvpRanked],
    me: &RankRequester,
    season: u8,
    tab: u8,
    kind: u8,
    race: i32,
) -> Option<Vec<u8>> {
    let mut w = ex(opcodes::EX_PVP_RANKING_LIST);
    w.write_u8(season);
    w.write_u8(tab);
    w.write_u8(kind);
    w.write_i32(race);
    if list.is_empty() || kind == 255 || race == 255 {
        w.write_i32(0);
        return Some(w.into_bytes());
    }
    if tab > 4 || !(0..RACES).contains(&race) {
        return None;
    }
    // The rows kept, each with its key in the whole list.
    let keep = |c: &PvpRanked| match tab {
        1 => c.race == race,
        2 => c.class_id == me.base_class,
        3 => me.clan_name.as_ref().is_some_and(|n| &c.clan_name == n),
        4 => me.friends.contains(&c.char_id),
        _ => true,
    };
    let sub: Vec<(i32, &PvpRanked)> = list
        .iter()
        .enumerate()
        .filter(|(_, c)| keep(c))
        .map(|(i, c)| (i as i32 + 1, c))
        .collect();
    let around_me = kind != 0 && tab <= 2;
    let shown: &[(i32, &PvpRanked)] = match tab {
        _ if around_me => match sub.iter().position(|(_, c)| c.char_id == me.char_id) {
            Some(i) => around(&sub, i),
            None => &[],
        },
        0 => &sub[..sub.len().min(150)],
        1 | 2 => &sub[..sub.len().min(100)],
        _ => &sub,
    };
    w.write_i32(shown.len() as i32);
    for (i, &(key, c)) in shown.iter().enumerate() {
        w.write_sized_string(&c.name);
        w.write_sized_string(&c.clan_name);
        w.write_i32(c.level);
        w.write_i32(c.race);
        w.write_i32(c.class_id);
        w.write_i64(i64::from(c.points));
        // The snapshot row, the same one: always found.
        w.write_i32(if around_me { key } else { i as i32 + 1 });
        w.write_i32(c.race_rank);
        w.write_i32(c.kills);
        w.write_i32(c.deaths);
    }
    Some(w.into_bytes())
}

/// `ExPvpRankingMyInfo` (0xFE:0x279): the requester's PvP points, rank
/// (twice, the snapshot's being the same), kills and deaths; zeros when
/// unranked.
pub fn ex_pvp_ranking_my_info(list: &[PvpRanked], char_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PVP_RANKING_MY_INFO);
    match list.iter().position(|c| c.char_id == char_id) {
        Some(i) => {
            let c = &list[i];
            w.write_i64(i64::from(c.points));
            w.write_i32(i as i32 + 1);
            w.write_i32(i as i32 + 1);
            w.write_i32(c.kills);
            w.write_i32(c.deaths);
        }
        None => {
            w.write_i64(0);
            for _ in 0..4 {
                w.write_i32(0);
            }
        }
    }
    w.into_bytes()
}

/// `ExPledgeRankingList` (0xFE:0x2B5): `category` 0 the top 150, else the
/// clans around the requester's. `members` is a clan's member count now, 0
/// for a clan gone.
pub fn ex_pledge_ranking_list(
    list: &[RankedClan],
    clan_id: i32,
    category: u8,
    members: impl Fn(i32) -> i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_RANKING_LIST);
    w.write_u8(category);
    let top = category == 0;
    let keyed: Vec<(i32, &RankedClan)> = list
        .iter()
        .enumerate()
        .map(|(i, c)| (i as i32 + 1, c))
        .collect();
    let shown: &[(i32, &RankedClan)] = if top {
        &keyed[..keyed.len().min(150)]
    } else {
        match list.iter().position(|c| c.clan_id == clan_id) {
            Some(i) => around(&keyed, i),
            None => &[],
        }
    };
    w.write_i32(shown.len() as i32);
    for (i, &(key, c)) in shown.iter().enumerate() {
        let rank = if top { i as i32 + 1 } else { key };
        w.write_i32(rank);
        // The snapshot row, the same one.
        w.write_i32(rank);
        w.write_sized_string(&c.clan_name);
        w.write_i32(c.clan_level);
        w.write_sized_string(&c.leader_name);
        w.write_i32(c.leader_level);
        w.write_i32(members(c.clan_id));
        w.write_i32(c.exp.min(i64::from(i32::MAX)) as i32);
    }
    w.into_bytes()
}

/// `ExPledgeRankingMyInfo` (0xFE:0x2B4): the requester's clan's rank (twice,
/// the snapshot's being the same) and exp; zeros without a clan, the rank 0
/// when unranked.
pub fn ex_pledge_ranking_my_info(
    list: &[RankedClan],
    clan_id: Option<i32>,
    clan_exp: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_RANKING_MY_INFO);
    let rank = clan_id
        .and_then(|id| list.iter().position(|c| c.clan_id == id))
        .map_or(0, |i| i as i32 + 1);
    w.write_i32(rank);
    w.write_i32(rank);
    w.write_i32(if clan_id.is_some() { clan_exp } else { 0 });
    w.into_bytes()
}
