//! Port of `data/xml/ClanLevelData` — `data/ClanLevelData.xml`
//! (`<clan level exp commonMembers eliteMembers>`).
//!
//! Salvation levels a clan by spending reputation: `exp` is the reputation
//! `Clan.levelUpClan` takes to leave `level` (level 15's 0 is never read, the
//! ladder stops below it). The two member columns replace the older
//! per-pledge-type cap table: `commonMembers` caps the main pledge (type 0),
//! `eliteMembers` every other type.
//!
//! Java sizes the three arrays at `EXPECTED_CLAN_LEVEL_DATA = 16` and indexes
//! them unchecked; a level past the table throws there, and answers 0 here.

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLAN_LEVEL_FILE: &str = "data/ClanLevelData.xml";

/// Java `EXPECTED_CLAN_LEVEL_DATA` — level 0 included.
const EXPECTED_CLAN_LEVEL_DATA: usize = 16;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ClanLevelData {
    /// Java `CLAN_EXP`.
    exp: Vec<i32>,
    /// Java `CLAN_COMMON_MEMBERS`.
    common_members: Vec<i32>,
    /// Java `CLAN_ELITE_MEMBERS`.
    elite_members: Vec<i32>,
    /// Java `MAX_CLAN_LEVEL` — the highest `level` read.
    max_level: i32,
}

impl ClanLevelData {
    pub fn load_from(file_path: &str) -> Self {
        let full_path = format!("{file_path}{CLAN_LEVEL_FILE}");
        let content = std::fs::read_to_string(&full_path).unwrap_or_else(|e| {
            let cwd = std::env::current_dir().unwrap();
            panic!("ClanLevelData: cannot read {full_path}: {e}, CWD: {cwd:?}")
        });
        let mut d = Self {
            exp: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            common_members: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            elite_members: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            max_level: 0,
        };
        for event in xml::events(&content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "clan" => {
                    let level = xml::attr_i32(&e, "level").unwrap_or(0);
                    let exp = xml::attr_i32(&e, "exp").unwrap_or(0);
                    let common = xml::attr_i32(&e, "commonMembers").unwrap_or(0);
                    let elite = xml::attr_i32(&e, "eliteMembers").unwrap_or(0);
                    if !(0..EXPECTED_CLAN_LEVEL_DATA as i32).contains(&level) {
                        continue;
                    }
                    d.max_level = d.max_level.max(level);
                    d.exp[level as usize] = exp;
                    d.common_members[level as usize] = common;
                    d.elite_members[level as usize] = elite;
                }
                _ => {}
            }
        }
        info!(
            "ClanLevelData: Loaded {} clan level data.",
            EXPECTED_CLAN_LEVEL_DATA - 1
        );
        d
    }

    fn at(v: &[i32], level: i32) -> i32 {
        usize::try_from(level)
            .ok()
            .and_then(|l| v.get(l))
            .copied()
            .unwrap_or(0)
    }

    /// Java `getLevelExp(clanLevel)` — the reputation the next level costs.
    pub fn level_exp(&self, level: i32) -> i32 {
        Self::at(&self.exp, level)
    }

    /// Java `getCommonMemberLimit(clanLevel)`.
    pub fn common_member_limit(&self, level: i32) -> i32 {
        Self::at(&self.common_members, level)
    }

    /// Java `getEliteMemberLimit(clanLevel)`.
    pub fn elite_member_limit(&self, level: i32) -> i32 {
        Self::at(&self.elite_members, level)
    }

    /// The cap every Java caller spells inline as `pledgeType == 0 ?
    /// getCommonMemberLimit(level) : getEliteMemberLimit(level)`.
    pub fn member_limit(&self, level: i32, pledge_type: i32) -> usize {
        let limit = if pledge_type == 0 {
            self.common_member_limit(level)
        } else {
            self.elite_member_limit(level)
        };
        limit.max(0) as usize
    }

    /// Java `getMaxLevel()`.
    pub fn max_level(&self) -> i32 {
        self.max_level
    }
}

#[cfg(test)]
mod tests {
    use super::ClanLevelData;

    /// Rows 0, 5 and 15 of the shipped table, verbatim.
    #[test]
    fn loads_the_dist_table() {
        let d = ClanLevelData::load_from(crate::data::DIST_GAME);
        assert_eq!(d.max_level(), 15);
        assert_eq!(d.level_exp(0), 35_000);
        assert_eq!(d.common_member_limit(0), 10);
        assert_eq!(d.elite_member_limit(0), 0);
        assert_eq!(d.level_exp(5), 965_000);
        assert_eq!(d.member_limit(5, 0), 42);
        assert_eq!(d.member_limit(5, 100), 8);
        assert_eq!(d.level_exp(15), 0);
        assert_eq!(d.member_limit(15, 0), 171);
        assert_eq!(d.member_limit(16, 0), 0);
    }
}
