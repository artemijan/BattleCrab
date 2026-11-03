//! `TrainingCamp.ini` (Java `TrainingCampConfig`): the Royal Training Camp
//! (`game_loop::character::training_camp`). Off in this dist.
//!
//! Only `TrainingCampEnable` is read: the duration, levels, premium flag and
//! multipliers feed `ExTrainingZone_Admission` and `TrainingHolder`'s
//! timers, which nothing on this dist reaches.

use commons::config::PropertiesParser;

pub const TRAINING_CAMP_CONFIG_FILE: &str = "config/TrainingCamp.ini";

#[derive(Debug, Clone, Default)]
pub struct TrainingCampConfig {
    /// `TrainingCampEnable` (False here): the daily reset of the durations.
    pub enabled: bool,
}

impl TrainingCampConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, TRAINING_CAMP_CONFIG_FILE);
        Self {
            enabled: p.get_bool("TrainingCampEnable", false),
        }
    }
}
