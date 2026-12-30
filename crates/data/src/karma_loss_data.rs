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

use crate::xml;
use quick_xml::events::Event;
use tracing::info;

pub const KARMA_LOSS_FILE: &str = "data/stats/players/karmaLoss.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct KarmaLossData {
    /// Java `_levelModifiers`, `PLAYER_MAXIMUM_LEVEL` slots.
    modifiers: Vec<f64>,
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
        let modifiers = parse_str(&content, player_maximum_level);
        info!("KarmaLossData: Loaded {} modifiers.", modifiers.len() - 1);
        Self { modifiers }
    }

    /// Java `KarmaLossData.getModifier(level)`: at or past the bound, the last
    /// slot.
    pub fn modifier(&self, level: i32) -> f64 {
        let last = self.modifiers.len() - 1;
        self.modifiers[(level.max(0) as usize).min(last)]
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            modifiers: vec![1.0],
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, level: i32, val: f64) {
        let level = level.max(0) as usize;
        if self.modifiers.len() <= level {
            self.modifiers.resize(level + 1, 1.0);
        }
        self.modifiers[level] = val;
    }
}

/// The table's slots: 1.0 for a level the file does not list, and no row at or
/// past `player_maximum_level`.
fn parse_str(content: &str, player_maximum_level: i32) -> Vec<f64> {
    let mut modifiers = vec![1.0; player_maximum_level.max(1) as usize];
    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "modifier" => {
                let (Some(level), Some(val)) =
                    (xml::attr_i32(&e, "level"), xml::attr_f64(&e, "val"))
                else {
                    continue;
                };
                if level < 0 || level >= player_maximum_level {
                    continue;
                }
                modifiers[level as usize] = val;
            }
            _ => {}
        }
    }
    modifiers
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A level without a row reads 1.0, a row at or past the bound is dropped,
    /// and a level past the table gets its last slot.
    #[test]
    fn a_level_outside_the_table_gets_its_nearest_slot() {
        let d = KarmaLossData {
            modifiers: parse_str(
                r#"<list>
                    <modifier level="1" val="0.5" />
                    <modifier level="2" />
                    <modifier level="3" val="8.25" />
                    <modifier level="4" val="99" />
                    <modifier level="-1" val="99" />
                </list>"#,
                4,
            ),
        };
        assert_eq!(d.modifier(1), 0.5);
        assert_eq!(d.modifier(2), 1.0, "no value in its row");
        assert_eq!(d.modifier(3), 8.25);
        assert_eq!(d.modifier(4), 8.25, "level 4 is past the bound");
        assert_eq!(d.modifier(150), 8.25);
        assert_eq!(d.modifier(-5), 1.0);
    }
}
