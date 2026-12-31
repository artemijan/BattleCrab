//! One number per player level, as `karmaLoss.xml` and `experienceLoss.xml`
//! list them.

use crate::xml;
use commons::unsigned::ToUnsigned;
use quick_xml::events::Event;

/// Java's array of `Config.PLAYER_MAXIMUM_LEVEL` slots, each 1.0 until a row
/// fills it.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct LevelTable(Vec<f64>);

impl LevelTable {
    /// The `<element level val>` rows of `content`, which the log counts under
    /// `name`. A row at or past
    /// `player_maximum_level` is dropped, and so is one with no value.
    pub(crate) fn load(
        name: &str,
        content: &str,
        element: &str,
        player_maximum_level: i32,
    ) -> Self {
        let mut slots = vec![1.0; player_maximum_level.max(1).to_usize()];
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != element {
                continue;
            }
            let (Some(level), Some(val)) = (xml::attr_i32(&e, "level"), xml::attr_f64(&e, "val"))
            else {
                continue;
            };
            if (0..player_maximum_level).contains(&level) {
                slots[level.to_usize()] = val;
            }
        }
        let table = Self(slots);
        tracing::info!("{name}: Loaded {} levels.", table.last());
        table
    }

    /// A table without rows.
    pub(crate) fn empty() -> Self {
        Self(vec![1.0])
    }

    /// The value of `level`; at or past the bound, the last slot's.
    pub(crate) fn at(&self, level: i32) -> f64 {
        self.0[level.to_usize().min(self.last())]
    }

    /// The highest level with a slot.
    pub(crate) fn last(&self) -> usize {
        self.0.len() - 1
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn set(&mut self, level: i32, val: f64) {
        let level = level.to_usize();
        if self.0.len() <= level {
            self.0.resize(level + 1, 1.0);
        }
        self.0[level] = val;
    }
}

#[cfg(test)]
mod tests {
    use crate::experience_loss_data::{EXPERIENCE_LOSS_FILE, ExperienceLossData};
    use crate::karma_loss_data::{KARMA_LOSS_FILE, KarmaLossData};

    #[test]
    fn a_level_without_a_value_gets_one_and_a_high_one_the_last_slot() {
        let dir = std::env::temp_dir().join(format!("l2r_level_table_{}", std::process::id()));
        let root = format!("{}/", dir.display());
        std::fs::create_dir_all(dir.join("data/stats/players")).unwrap();
        for (file, element) in [
            (KARMA_LOSS_FILE, "modifier"),
            (EXPERIENCE_LOSS_FILE, "experience"),
        ] {
            let xml = format!(
                r#"<list>
                <{element} level="1" val="0.5" />
                <{element} level="2" />
                <{element} level="4" val="8.25" />
                <{element} level="5" val="99" />
                <{element} level="-1" val="99" />
                </list>"#
            );
            std::fs::write(dir.join(file), xml).unwrap();
        }
        // Slots 0 to 4.
        let karma = KarmaLossData::load_from_with(&root, 5);
        let experience = ExperienceLossData::load_from_with(&root, 5);
        let _ = std::fs::remove_dir_all(&dir);
        for (level, value, why) in [
            (1, 0.5, "its row"),
            (2, 1.0, "no value in its row"),
            (3, 1.0, "not in the file"),
            (4, 8.25, "the last slot"),
            (5, 8.25, "the bound itself is not read"),
            (150, 8.25, "past the bound"),
            (500, 8.25, "past the bound"),
            (-1, 1.0, "below the table"),
            (-5, 1.0, "below the table"),
        ] {
            assert_eq!(karma.modifier(level), value, "karma, {level}: {why}");
            assert_eq!(
                experience.percent_lost(level),
                value,
                "experience, {level}: {why}"
            );
        }
    }
}
