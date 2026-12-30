//! Port of `data/xml/ExperienceLossData` — per-level XP percentage lost on
//! death, from `data/stats/players/experienceLoss.xml` (`<experience level
//! val>`).
//!
//! Java sizes the table by `Config.PLAYER_MAXIMUM_LEVEL` (the ini value **plus
//! one**), fills it with `1.0`, and drops every row at or above that bound. A
//! level the file does not name therefore reads `1.0`, and a request at or past
//! the bound answers with the table's last slot.

use crate::xml;
use quick_xml::events::Event;
use tracing::info;

pub const EXPERIENCE_LOSS_FILE: &str = "data/stats/players/experienceLoss.xml";

/// Java's `Arrays.fill(_levelPercentLost, 1d)`.
const DEFAULT_PERCENT_LOST: f64 = 1.0;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ExperienceLossData {
    /// `percent[level]`, `PLAYER_MAXIMUM_LEVEL` slots (Java `_levelPercentLost`).
    percent: Vec<f64>,
}

impl ExperienceLossData {
    /// The table under this dist's shipped `MaximumPlayerLevel`.
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, crate::experience::DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is Java's `PlayerConfig.PLAYER_MAXIMUM_LEVEL`,
    /// already incremented.
    pub fn load_from_with(file_path: &str, player_maximum_level: i32) -> Self {
        // With no file every level keeps the default.
        let content = std::fs::read_to_string(format!("{file_path}{EXPERIENCE_LOSS_FILE}"))
            .unwrap_or_default();
        Self::parse_str(&content, player_maximum_level)
    }

    fn parse_str(content: &str, player_maximum_level: i32) -> Self {
        let size = player_maximum_level.max(1) as usize;
        let mut percent = vec![DEFAULT_PERCENT_LOST; size];
        for event in xml::events(content) {
            match event {
                Event::Empty(e) | Event::Start(e) if e.name().as_ref() == "experience" => {
                    let (Some(level), Some(val)) =
                        (xml::attr_i32(&e, "level"), xml::attr_f64(&e, "val"))
                    else {
                        continue;
                    };
                    if level < 0 || level >= player_maximum_level {
                        continue;
                    }
                    percent[level as usize] = val;
                }
                _ => {}
            }
        }
        info!("ExperienceLossData: Loaded {} levels.", percent.len() - 1);
        Self { percent }
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            percent: vec![DEFAULT_PERCENT_LOST],
        }
    }

    /// Java `getPercentLost(level)`: at or above the bound, the last slot.
    pub fn percent_lost(&self, level: i32) -> f64 {
        let last = self.percent.len() - 1;
        let idx = (level.max(0) as usize).min(last);
        self.percent[idx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_level_loses_one_percent_and_a_high_one_the_last_slot() {
        // `PLAYER_MAXIMUM_LEVEL` 4: slots 0 to 3.
        let data = ExperienceLossData::parse_str(
            r#"<list>
            <experience level="1" val="10.0" />
            <experience level="3" val="5.5" />
            <experience level="4" val="9.0" />
            <experience level="-1" val="9.0" />
            </list>"#,
            4,
        );
        assert_eq!(data.percent_lost(1), 10.0);
        assert_eq!(data.percent_lost(2), 1.0, "not in the file");
        assert_eq!(data.percent_lost(3), 5.5);
        assert_eq!(data.percent_lost(4), 5.5, "the bound itself is not read");
        assert_eq!(data.percent_lost(500), 5.5);
        assert_eq!(data.percent_lost(-1), 1.0);
    }
}
