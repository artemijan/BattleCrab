//! Port of `data/xml/KarmaLossData` — `data/stats/players/karmaLoss.xml`
//! (`<modifier level val>`), the per-level divisor in
//! `Formulas.calculateKarmaLost`.
//!
//! One number per level, and it is what makes karma decay *slower* the higher a
//! PK is: the level-1 divisor is 0.77 and the level-110 one is 4249.78.
//!
//! Java sizes the table by `Config.PLAYER_MAXIMUM_LEVEL` (the ini value **plus
//! one**), fills it with `1.0`, and drops every row at or above that bound;
//! `getModifier` answers a level at or past the bound with the last slot.

use crate::level_table::LevelTable;
use tracing::info;

pub const KARMA_LOSS_FILE: &str = "data/stats/players/karmaLoss.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct KarmaLossData {
    /// Java `_levelModifiers`.
    modifiers: LevelTable,
}

impl Default for KarmaLossData {
    fn default() -> Self {
        Self::empty()
    }
}

impl KarmaLossData {
    /// The table under this dist's shipped `MaximumPlayerLevel`.
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, crate::experience::DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is Java's `PlayerConfig.PLAYER_MAXIMUM_LEVEL`,
    /// already incremented.
    pub fn load_from_with(file_path: &str, player_maximum_level: i32) -> Self {
        let content = crate::xml::read_required("KarmaLossData", file_path, KARMA_LOSS_FILE);
        let modifiers = LevelTable::parse(&content, "modifier", player_maximum_level);
        info!("KarmaLossData: Loaded {} modifiers.", modifiers.last());
        Self { modifiers }
    }

    /// Java `KarmaLossData.getModifier(level)`: at or past the bound, the last
    /// slot.
    pub fn modifier(&self, level: i32) -> f64 {
        self.modifiers.at(level)
    }

    #[doc(hidden)]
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
