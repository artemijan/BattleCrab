use crate::level_table::LevelTable;

pub const KARMA_LOSS_FILE: &str = "data/stats/players/karmaLoss.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct KarmaLossData {
    modifiers: LevelTable,
}

impl Default for KarmaLossData {
    fn default() -> Self {
        Self::empty()
    }
}

impl KarmaLossData {
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, crate::experience::DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is already incremented.
    #[must_use]
    pub fn load_from_with(root: &str, player_maximum_level: i32) -> Self {
        let content = crate::xml::read_required("KarmaLossData", root, KARMA_LOSS_FILE);
        Self {
            modifiers: LevelTable::load(
                "KarmaLossData",
                &content,
                "modifier",
                player_maximum_level,
            ),
        }
    }

    #[must_use]
    pub fn modifier(&self, level: i32) -> f64 {
        self.modifiers.at(level)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            modifiers: LevelTable::empty(),
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, level: i32, val: f64) {
        self.modifiers.set(level, val);
    }
}
