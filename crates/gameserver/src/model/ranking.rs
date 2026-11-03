//! `RankManager`'s lists: the character ranking the ranking window, the
//! UserInfo crown and the chat tier read, the PvP ranking and the clan
//! ranking.

use bevy_ecs::component::Component;
use std::collections::HashMap;

/// One ranked character, `RankManager._mainList`'s `StatSet`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankedChar {
    pub char_id: i32,
    pub name: String,
    /// The clan's name at the update, "" without one.
    pub clan_name: String,
    pub level: i32,
    /// The base class.
    pub class_id: i32,
    pub race: i32,
    pub race_rank: i32,
    pub class_rank: i32,
}

/// One character of the PvP ranking, `_mainPvpList`'s `StatSet`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PvpRanked {
    pub char_id: i32,
    pub name: String,
    /// The clan's name at the update, "" without one.
    pub clan_name: String,
    pub level: i32,
    /// The base class.
    pub class_id: i32,
    pub race: i32,
    pub kills: i32,
    pub deaths: i32,
    /// The PvP kills.
    pub points: i32,
    pub race_rank: i32,
}

/// One clan of the clan ranking, `_mainClanList`'s `StatSet`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RankedClan {
    pub clan_id: i32,
    pub clan_name: String,
    pub clan_level: i32,
    pub leader_name: String,
    pub leader_level: i32,
    pub exp: i64,
}

/// `RankManager`'s lists. Java's snapshot lists are the same maps as the
/// main ones (`_snapshotList = _mainList` before clearing it), so there is
/// only the one of each.
#[derive(Debug, Default)]
pub struct CharRanking {
    /// Best first: the server rank is the index plus one.
    pub list: Vec<RankedChar>,
    /// Character id → index into `list`.
    pub by_char: HashMap<i32, usize>,
    /// The PvP ranking, best first.
    pub pvp: Vec<PvpRanked>,
    /// The clan ranking, best first.
    pub clans: Vec<RankedClan>,
    /// `RankManager.CURRENT_TIME - TIME_LIMIT`: characters seen since then
    /// are ranked. Fixed when the manager starts, as Java's constant is.
    pub since: i64,
}

impl CharRanking {
    pub fn set(&mut self, list: Vec<RankedChar>) {
        self.by_char = list
            .iter()
            .enumerate()
            .map(|(i, c)| (c.char_id, i))
            .collect();
        self.list = list;
    }

    pub fn entry(&self, char_id: i32) -> Option<(i32, &RankedChar)> {
        self.by_char
            .get(&char_id)
            .map(|&i| (i as i32 + 1, &self.list[i]))
    }

    /// `getPlayerGlobalRank`: 0 when unranked.
    pub fn global_rank(&self, char_id: i32) -> i32 {
        self.entry(char_id).map_or(0, |(rank, _)| rank)
    }

    /// `getPlayerRaceRank`.
    pub fn race_rank(&self, char_id: i32) -> i32 {
        self.entry(char_id).map_or(0, |(_, c)| c.race_rank)
    }

    /// The UserInfo and ExCharInfo crown: 1 for the server's first, 2 for a
    /// race's first.
    pub fn crown(&self, char_id: i32) -> i32 {
        if self.global_rank(char_id) == 1 {
            1
        } else if self.race_rank(char_id) == 1 {
            2
        } else {
            0
        }
    }

    /// `CreatureSay`'s rank byte: 1 for the top 10, 2 to 50, 3 to 100.
    pub fn chat_tier(&self, char_id: i32) -> u8 {
        match self.global_rank(char_id) {
            1..=10 => 1,
            11..=50 => 2,
            51..=100 => 3,
            _ => 0,
        }
    }
}

/// `RankingHistory`'s cache on the player: the rows last read and when they
/// may be read again.
#[derive(Component, Debug, Default, Clone)]
pub struct RankingHistoryCache {
    /// `_nextUpdate`, epoch ms; 0 before the first read.
    pub next_update: i64,
    /// `(day, rank, exp)`, latest day first.
    pub rows: Vec<(i32, i32, i64)>,
}
