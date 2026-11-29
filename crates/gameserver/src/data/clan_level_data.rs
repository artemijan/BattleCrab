//! Port of `data/xml/ClanLevelData` — `data/ClanLevelData.xml`: the clan exp
//! each level starts at (`<clan level exp>`).

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLAN_LEVEL_FILE: &str = "data/ClanLevelData.xml";

/// Java `ClanLevelData.EXPECTED_CLAN_LEVEL_DATA`: the size of the exp table.
const EXPECTED_CLAN_LEVEL_DATA: usize = 12;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClanLevelData {
    exp: [i32; EXPECTED_CLAN_LEVEL_DATA],
    max_level: i32,
    max_exp: i32,
}

impl Default for ClanLevelData {
    fn default() -> Self {
        Self {
            exp: [0; EXPECTED_CLAN_LEVEL_DATA],
            max_level: 0,
            max_exp: 0,
        }
    }
}

impl ClanLevelData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLAN_LEVEL_FILE}")) {
            for event in xml::events(&content) {
                let (Event::Empty(e) | Event::Start(e)) = event else {
                    continue;
                };
                if e.name().as_ref() != "clan" {
                    continue;
                }
                let int = |key: &str| xml::attr_str(&e, key).and_then(|v| v.trim().parse().ok());
                let (Some(level), Some(exp)) = (int("level"), int("exp")) else {
                    continue;
                };
                data.max_level = data.max_level.max(level);
                data.max_exp = data.max_exp.max(exp);
                if let Some(slot) = usize::try_from(level)
                    .ok()
                    .and_then(|l| data.exp.get_mut(l))
                {
                    *slot = exp;
                }
            }
        }
        info!(
            "ClanLevelData: Loaded {} clan level data.",
            EXPECTED_CLAN_LEVEL_DATA - 1
        );
        data
    }

    /// `getLevelExp(level)`; 0 past the table, where Java would throw.
    pub fn level_exp(&self, level: i32) -> i32 {
        usize::try_from(level)
            .ok()
            .and_then(|l| self.exp.get(l))
            .copied()
            .unwrap_or(0)
    }

    pub fn max_level(&self) -> i32 {
        self.max_level
    }

    pub fn max_exp(&self) -> i32 {
        self.max_exp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_clan_levels() {
        let data = ClanLevelData::load_from(crate::data::DIST_GAME);
        assert_eq!((data.max_level(), data.max_exp()), (11, 20_000_000));
        assert_eq!(data.level_exp(3), 5_000);
        assert_eq!(data.level_exp(11), 20_000_000);
    }
}
