use commons::ini_settings;

#[derive(Debug, Clone, PartialEq)]
pub struct TrainingCampConfig {
    pub enabled: bool,
    pub premium_only: bool,
    /// Seconds per day.
    pub max_duration: i64,
    /// Exclusive: a character must be above it.
    pub min_level: i32,
    /// Exclusive: a character must be below it.
    pub max_level: i32,
    pub exp_multiplier: f64,
    pub sp_multiplier: f64,
}

ini_settings!(TrainingCampConfig, "config/TrainingCamp.ini", {
    enabled: get_bool("TrainingCampEnable", false),
    premium_only: get_bool("TrainingCampPremiumOnly", false),
    max_duration: get_int("TrainingCampDuration", 18_000),
    min_level: get_int("TrainingCampMinLevel", 18),
    max_level: get_int("TrainingCampMaxLevel", 127),
    exp_multiplier: get_float("TrainingCampExpMultiplier", 1.0),
    sp_multiplier: get_float("TrainingCampSpMultiplier", 1.0),
});
