//! `HuntPass.ini` (Java `HuntPassConfig`): the Season Pass
//! (`game_loop::character::hunt_pass`). Off in this dist.

use commons::config::PropertiesParser;

pub const HUNT_PASS_CONFIG_FILE: &str = "config/HuntPass.ini";

#[derive(Debug, Clone)]
pub struct HuntPassConfig {
    /// `EnabledHuntPass` (Java default True, False here): without it a
    /// player has no hunt pass and every request is ignored.
    pub enabled: bool,
    /// `PremiumItemId` (91663) and `PremiumItemCount` (3600): the premium
    /// track's price.
    pub premium_item_id: i32,
    pub premium_item_count: i64,
    /// `PointsForStep` (2400): kills per step.
    pub points_for_step: i32,
    /// `DayOfMonth` (Java default 1, 16 here): the season ends on this day at
    /// 6:30.
    pub period: i32,
}

impl Default for HuntPassConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            premium_item_id: 91663,
            premium_item_count: 3600,
            points_for_step: 2400,
            period: 1,
        }
    }
}

impl HuntPassConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let p = PropertiesParser::load_rel(root, HUNT_PASS_CONFIG_FILE);
        Self {
            enabled: p.get_bool("EnabledHuntPass", d.enabled),
            premium_item_id: p.get_int("PremiumItemId", d.premium_item_id),
            premium_item_count: i64::from(p.get_int("PremiumItemCount", 3600)),
            points_for_step: p.get_int("PointsForStep", d.points_for_step),
            period: p.get_int("DayOfMonth", d.period),
        }
    }
}
