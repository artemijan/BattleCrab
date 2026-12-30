//! Port of `data/xml/ExperienceData` — cumulative XP required per level from
//! `data/stats/players/experience.xml`, and the level cap that comes out of it.
//!
//! # The cap is two numbers multiplied by an off-by-one
//!
//! Java never treats the table's `maxLevel` as the cap. `parseDocument` reads
//! it and immediately adds one — `MAX_LEVEL = maxLevel + 1` — then clamps that
//! to `Config.PLAYER_MAXIMUM_LEVEL`, which `Config.load` has *also* already
//! incremented. Both `+ 1`s are deliberate: the exp cap is
//! `getExpForLevel(MAX_LEVEL) - 1`, one point short of the row **above** the
//! highest attainable level, so the table needs that extra row to exist and
//! `MAX_LEVEL` names it. Java's own boot log says as much — it prints
//! `MAX_LEVEL - 1` as "Max Player Level".
//!
//! On this dist that is `min(110 + 1, 110 + 1) = 111`, so the highest level a
//! character reaches is **110** — the Salvation cap. [`ExperienceData::max_level`]
//! is Java's `MAX_LEVEL`, so every consumer spells the cap `max_level - 1`
//! exactly as the Java expressions do.
//!
//! Two consequences carried over with it: rows above `PLAYER_MAXIMUM_LEVEL` or
//! above `MAX_LEVEL` are **not loaded** (the file's level-111 row is the one
//! above the cap, so it is read), and `getExpForLevel` of anything past the cap
//! answers with the last row that was.
//!
//! # `maxPetLevel`
//!
//! `MAX_PET_LEVEL = min(maxPetLevel + 1, MAX_LEVEL + 1)` — 111 here, so a pet
//! stops at level 110 (`PetStat.getMaxLevel`, read by the pet exp gain).

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

pub const EXPERIENCE_FILE: &str = "data/stats/players/experience.xml";

/// This dist's `MaximumPlayerLevel + 1` — the value [`ExperienceData::load_from`]
/// assumes, so the cached test snapshot is the shipped configuration. The
/// server passes the real one through `DataOptions`.
pub const DIST_PLAYER_MAXIMUM_LEVEL: i32 = 111;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ExperienceData {
    /// `exp_for_level[level]` = cumulative XP to reach `level` (Java `tolevel`).
    exp_for_level: Vec<i64>,
    /// `training_rates[level]`: the Training Camp's `trainingRate`.
    #[serde(default)]
    training_rates: Vec<f64>,
    /// Java `MAX_LEVEL`: one **above** the highest attainable level. See the
    /// module header — `max_level - 1` is the cap a player can reach.
    pub max_level: u8,
    /// Java `_maxPetLevel`: likewise one above the highest level a pet reaches.
    pub max_pet_level: u8,
}

impl ExperienceData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    /// The table under this dist's shipped `MaximumPlayerLevel`.
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, DIST_PLAYER_MAXIMUM_LEVEL)
    }

    /// `player_maximum_level` is Java's `Config.PLAYER_MAXIMUM_LEVEL` — the
    /// `Player.ini` value **already incremented**, as
    /// [`crate::config::CharacterConfig::maximum_player_level`] stores it.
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
                Ok(Event::Empty(e)) | Ok(Event::Start(e)) => match e.name().as_ref() {
                    "table" => {
                        for a in e.attributes().flatten() {
                            match a.key.as_ref() {
                                "maxLevel" => table_max_level = a.value.parse().unwrap_or(0),
                                "maxPetLevel" => table_max_pet_level = a.value.parse().unwrap_or(0),
                                _ => {}
                            }
                        }
                        // `MAX_LEVEL = maxLevel + 1`, clamped to
                        // `PLAYER_MAXIMUM_LEVEL` — before the rows, which it bounds.
                        max_level = (table_max_level + 1).min(player_maximum_level);
                        // "Pet level should not exceed owner level."
                        max_pet_level = (table_max_pet_level + 1).min(max_level + 1);
                    }
                    "experience" => {
                        let mut level = 0i32;
                        let mut tolevel = 0i64;
                        let mut training_rate = 0f64;
                        for a in e.attributes().flatten() {
                            match a.key.as_ref() {
                                "level" => level = a.value.parse().unwrap_or(0),
                                "tolevel" => tolevel = a.value.parse().unwrap_or(0),
                                "trainingRate" => training_rate = a.value.parse().unwrap_or(0.0),
                                _ => {}
                            }
                        }
                        // Java `return`s from the row lambda: a row above
                        // either bound is skipped.
                        if level > player_maximum_level || level > max_level {
                            continue;
                        }
                        entries.push((level as u8, tolevel, training_rate));
                    }
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Err(e) => panic!("ExperienceData: parse error in {EXPERIENCE_FILE}: {e}"),
                _ => {}
            }
        }

        let max_level = max_level.max(0) as u8;
        let max_pet_level = max_pet_level.max(0) as u8;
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
    pub fn empty() -> Self {
        Self {
            exp_for_level: vec![0, 0],
            training_rates: Vec::new(),
            max_level: 0,
            max_pet_level: 0,
        }
    }

    /// Synthetic cumulative table for unit tests: `table[level] = tolevel`.
    /// Pets get Java's ceiling, one above `max_level`.
    #[doc(hidden)]
    pub fn from_table(exp_for_level: Vec<i64>, max_level: u8) -> Self {
        Self {
            exp_for_level,
            training_rates: Vec::new(),
            max_level,
            max_pet_level: max_level.saturating_add(1),
        }
    }

    /// `getExpForLevel(level)`. Java answers anything past
    /// `PLAYER_MAXIMUM_LEVEL` with that level's row, and the table stops there
    /// — so clamping to the last row loaded is the same answer.
    pub fn exp_for_level(&self, level: i32) -> i64 {
        let idx = level.clamp(1, self.exp_for_level.len() as i32 - 1) as usize;
        self.exp_for_level[idx]
    }

    /// `getTrainingRate(level)`, clamped the same way as
    /// [`Self::exp_for_level`]; 0 for a table without the column.
    pub fn training_rate(&self, level: i32) -> f64 {
        let last = self.training_rates.len() as i32 - 1;
        if last < 0 {
            return 0.0;
        }
        self.training_rates[level.clamp(0, last) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Levels 1 to 4, the row above them and one row too many.
    const TABLE: &str = r#"<table maxLevel="4" maxPetLevel="3">
        <experience level="1" tolevel="0" />
        <experience level="2" tolevel="10" />
        <experience level="3" tolevel="30" trainingRate="0.4" />
        <experience level="4" tolevel="60" trainingRate="0.5" />
        <experience level="5" tolevel="100" trainingRate="0.6" />
        <experience level="6" tolevel="999" trainingRate="0.9" />
        </table>"#;

    /// `MAX_LEVEL` is the smaller of the table's maximum plus one and the
    /// configured one; pets stop at the table's, but no more than one above the
    /// owner's; no row above the cap is read.
    #[test]
    fn the_cap_is_the_lower_of_the_table_and_the_config() {
        // (configured, max level, max pet level, exp past the cap)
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
