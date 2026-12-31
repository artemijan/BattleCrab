//! Port of `data/xml/ExperienceLossData` — per-level XP percentage lost on
//! death, from `data/stats/players/experienceLoss.xml` (`<experience level
//! val>`).
//!
//! Java sizes the table by `Config.PLAYER_MAXIMUM_LEVEL` (the ini value **plus
//! one**), fills it with `1.0`, and drops every row at or above that bound. A
//! level the file does not name therefore reads `1.0`, and a request at or past
//! the bound answers with the table's last slot.

use crate::level_table::LevelTable;

pub const EXPERIENCE_LOSS_FILE: &str = "data/stats/players/experienceLoss.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ExperienceLossData {
    /// Java `_levelPercentLost`.
    percent: LevelTable,
}

impl ExperienceLossData {
    /// The table under this dist's shipped `MaximumPlayerLevel`.
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, crate::experience::DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is Java's `PlayerConfig.PLAYER_MAXIMUM_LEVEL`,
    /// already incremented.
    #[must_use]
    pub fn load_from_with(root: &str, player_maximum_level: i32) -> Self {
        // With no file every level keeps the default.
        let content = crate::xml::read_or_empty(root, EXPERIENCE_LOSS_FILE);
        Self {
            percent: LevelTable::load(
                "ExperienceLossData",
                &content,
                "experience",
                player_maximum_level,
            ),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            percent: LevelTable::empty(),
        }
    }

    /// Java `getPercentLost(level)`: at or above the bound, the last slot.
    #[must_use]
    pub fn percent_lost(&self, level: i32) -> f64 {
        self.percent.at(level)
    }
}
