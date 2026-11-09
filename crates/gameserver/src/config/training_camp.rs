//! `TrainingCamp.ini` (Java `TrainingCampConfig`): the Royal Training Camp
//! (`game_loop::character::training_camp`). Off in this dist.
//!
//! Only `TrainingCampEnable` is read. `TrainingCampDuration` and the exp/sp
//! multipliers feed `ExTrainingZone_Admission` and `TrainingHolder`'s
//! timers, and nothing in Essence builds a `TrainingHolder` or sends the
//! admission packet (the `TrainingZone` instance script is another feature
//! and reads none of these), so they are unreachable in Java as well. The
//! premium flag and the level bounds have no reader at all.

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
