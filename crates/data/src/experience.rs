use commons::number::ToNumber;
use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

pub const EXPERIENCE_FILE: &str = "data/stats/players/experience.xml";

/// The configured max level plus one.
pub const DIST_PLAYER_MAXIMUM_LEVEL: i32 = 111;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ExperienceData {
    exp_for_level: Vec<i64>,
    #[serde(default)]
    training_rates: Vec<f64>,
    /// One above the highest attainable level: a player's cap is `max_level -
    /// 1`.
    pub max_level: u8,
    /// One above the highest level a pet reaches.
    pub max_pet_level: u8,
}

impl ExperienceData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is the configured value already incremented.
    #[must_use]
    pub fn load_from_with(file_path: &str, player_maximum_level: i32) -> Self {
        let content = crate::xml::read_required("ExperienceData", file_path, EXPERIENCE_FILE);
        Self::parse_str(&content, player_maximum_level)
    }

    fn parse_str(content: &str, player_maximum_level: i32) -> Self {
        let mut reader = Reader::from_str(content);
        let mut table_max_level = 0i32;
        let mut table_max_pet_level = 0i32;
        let mut max_level = 0i32;
        let mut max_pet_level = 0i32;
        let mut entries: Vec<(u8, i64, f64)> = Vec::new();

        loop {
            match reader.read_event() {
                Ok(Event::Empty(e) | Event::Start(e)) => match e.name().as_ref() {
                    "table" => {
                        for a in e.attributes().flatten() {
                            match a.key.as_ref() {
                                "maxLevel" => table_max_level = a.value.parse().unwrap_or(0),
                                "maxPetLevel" => table_max_pet_level = a.value.parse().unwrap_or(0),
                                _ => {}
                            }
                        }
                        max_level = (table_max_level + 1).min(player_maximum_level);
                        max_pet_level = (table_max_pet_level + 1).min(max_level + 1);
                    }
                    "experience" => {
                        let level = crate::xml::attr_i32(&e, "level").unwrap_or(0);
                        let tolevel = crate::xml::attr_i64(&e, "tolevel").unwrap_or(0);
                        let training_rate = crate::xml::attr_f64(&e, "trainingRate").unwrap_or(0.0);
                        if level > player_maximum_level || level > max_level {
                            continue;
                        }
                        entries.push((level.to_u8(), tolevel, training_rate));
                    }
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Err(e) => panic!("ExperienceData: parse error in {EXPERIENCE_FILE}: {e}"),
                _ => {}
            }
        }

        let max_level = max_level.to_u8();
        let max_pet_level = max_pet_level.to_u8();
        let top = entries.iter().map(|(l, _, _)| *l).max().unwrap_or(0) as usize;
        let mut exp_for_level = vec![0i64; top + 1];
        let mut training_rates = vec![0f64; top + 1];
        for (level, tolevel, training_rate) in entries {
            exp_for_level[level as usize] = tolevel;
            training_rates[level as usize] = training_rate;
        }
        info!("ExperienceData: Loaded {} levels.", top);
        info!("ExperienceData: Max Player Level is {}.", max_level - 1);
        info!("ExperienceData: Max Pet Level is {}.", max_pet_level - 1);
        Self {
            exp_for_level,
            training_rates,
            max_level,
            max_pet_level,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            exp_for_level: vec![0, 0],
            training_rates: Vec::new(),
            max_level: 0,
            max_pet_level: 0,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn from_table(exp_for_level: Vec<i64>, max_level: u8) -> Self {
        Self {
            exp_for_level,
            training_rates: Vec::new(),
            max_level,
            max_pet_level: max_level.saturating_add(1),
        }
    }

    #[must_use]
    pub fn exp_for_level(&self, level: i32) -> i64 {
        let idx = level
            .clamp(1, self.exp_for_level.len().to_i32() - 1)
            .to_usize();
        self.exp_for_level[idx]
    }

    #[must_use]
    pub fn training_rate(&self, level: i32) -> f64 {
        let last = self.training_rates.len().to_i32() - 1;
        if last < 0 {
            return 0.0;
        }
        self.training_rates[level.clamp(0, last).to_usize()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = r#"<table maxLevel="4" maxPetLevel="3">
        <experience level="1" tolevel="0" />
        <experience level="2" tolevel="10" />
        <experience level="3" tolevel="30" trainingRate="0.4" />
        <experience level="4" tolevel="60" trainingRate="0.5" />
        <experience level="5" tolevel="100" trainingRate="0.6" />
        <experience level="6" tolevel="999" trainingRate="0.9" />
        </table>"#;

    #[test]
    fn the_cap_is_the_lower_of_the_table_and_the_config() {
        for (configured, max_level, max_pet_level, top) in [
            (5, 5, 4, 100),
            (200, 5, 4, 100),
            (3, 3, 4, 30),
            (2, 2, 3, 10),
        ] {
            let d = ExperienceData::parse_str(TABLE, configured);
            assert_eq!(d.max_level, max_level, "configured {configured}");
            assert_eq!(d.max_pet_level, max_pet_level, "configured {configured}");
            assert_eq!(d.exp_for_level(i32::from(d.max_level)), top);
            assert_eq!(d.exp_for_level(999), top, "configured {configured}");
            assert_eq!(d.exp_for_level(2), 10);
        }
    }

    #[test]
    fn training_rates_come_with_the_table() {
        let d = ExperienceData::parse_str(TABLE, 5);
        assert_eq!(d.training_rate(2), 0.0, "a row without the column");
        assert_eq!(d.training_rate(3), 0.4);
        assert_eq!(d.training_rate(500), 0.6, "the last row past the table");
        assert_eq!(ExperienceData::empty().training_rate(40), 0.0);
    }
}
