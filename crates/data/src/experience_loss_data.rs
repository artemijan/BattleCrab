use crate::level_table::LevelTable;

pub const EXPERIENCE_LOSS_FILE: &str = "data/stats/players/experienceLoss.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ExperienceLossData {
    percent: LevelTable,
}

impl ExperienceLossData {
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, crate::experience::DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is already incremented.
    #[must_use]
    pub fn load_from_with(root: &str, player_maximum_level: i32) -> Self {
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

    #[must_use]
    pub fn percent_lost(&self, level: i32) -> f64 {
        self.percent.at(level)
    }
}
