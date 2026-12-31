//! `TrainingCamp.ini` (Java `TrainingCampConfig`): the Royal Training Camp
//! (`game_loop::character::training_camp`). On in this dist, premium only.

use commons::ini_settings;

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

// Java's defaults for an absent file.
ini_settings!(TrainingCampConfig, "config/TrainingCamp.ini", {
    enabled: get_bool("TrainingCampEnable", false),
    premium_only: get_bool("TrainingCampPremiumOnly", false),
    max_duration: get_int("TrainingCampDuration", 18_000),
    min_level: get_int("TrainingCampMinLevel", 18),
    max_level: get_int("TrainingCampMaxLevel", 127),
    exp_multiplier: get_float("TrainingCampExpMultiplier", 1.0),
    sp_multiplier: get_float("TrainingCampSpMultiplier", 1.0),
});
