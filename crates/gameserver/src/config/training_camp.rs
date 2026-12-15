//! `TrainingCamp.ini` (Java `TrainingCampConfig`): the Royal Training Camp
//! (`game_loop::character::training_camp`). On in this dist, premium only.

use commons::config::PropertiesParser;

pub const TRAINING_CAMP_CONFIG_FILE: &str = "config/TrainingCamp.ini";

#[derive(Debug, Clone, PartialEq)]
pub struct TrainingCampConfig {
    /// `TrainingCampEnable`.
    pub enabled: bool,
    /// `TrainingCampPremiumOnly`: only premium accounts may enter.
    pub premium_only: bool,
    /// `TrainingCampDuration`: the daily allowance, in seconds.
    pub max_duration: i64,
    /// `TrainingCampMinLevel`: a character must be above it.
    pub min_level: i32,
    /// `TrainingCampMaxLevel`: a character must be below it.
    pub max_level: i32,
    /// `TrainingCampExpMultiplier`.
    pub exp_multiplier: f64,
    /// `TrainingCampSpMultiplier`.
    pub sp_multiplier: f64,
}

impl Default for TrainingCampConfig {
    /// Java's defaults for an absent file.
    fn default() -> Self {
        Self {
            enabled: false,
            premium_only: false,
            max_duration: 18_000,
            min_level: 18,
            max_level: 127,
            exp_multiplier: 1.0,
            sp_multiplier: 1.0,
        }
    }
}

impl TrainingCampConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, TRAINING_CAMP_CONFIG_FILE);
        let d = Self::default();
        Self {
            enabled: p.get_bool("TrainingCampEnable", d.enabled),
            premium_only: p.get_bool("TrainingCampPremiumOnly", d.premium_only),
            max_duration: i64::from(p.get_int("TrainingCampDuration", d.max_duration as i32)),
            min_level: p.get_int("TrainingCampMinLevel", d.min_level),
            max_level: p.get_int("TrainingCampMaxLevel", d.max_level),
            exp_multiplier: f64::from(
                p.get_float("TrainingCampExpMultiplier", d.exp_multiplier as f32),
            ),
            sp_multiplier: f64::from(
                p.get_float("TrainingCampSpMultiplier", d.sp_multiplier as f32),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_turns_it_on_for_premium_accounts() {
        let cfg = TrainingCampConfig::load_from(crate::data::DIST_GAME);
        assert_eq!(
            cfg,
            TrainingCampConfig {
                enabled: true,
                premium_only: true,
                ..TrainingCampConfig::default()
            }
        );
    }
}
