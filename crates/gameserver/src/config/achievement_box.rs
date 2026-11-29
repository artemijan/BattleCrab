//! `AchievementBox.ini` (Java `AchievementBoxConfig`): the achievement box
//! (`game_loop::character::achievement_box`).

use commons::config::PropertiesParser;

pub const ACHIEVEMENT_BOX_CONFIG_FILE: &str = "config/AchievementBox.ini";

#[derive(Debug, Clone)]
pub struct AchievementBoxConfig {
    /// `EnabledAchievementBox` (True): the boxes load, store, earn points and
    /// answer only with it.
    pub enabled: bool,
    /// `PointsForReward` (1,000 kills).
    pub points_for_reward: i32,
    /// `EnabledAchievementPvP` (True): PvP kills earn points.
    pub pvp_enabled: bool,
    /// `PointsForPvpReward` (5 kills).
    pub pvp_points_for_reward: i32,
}

impl Default for AchievementBoxConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            points_for_reward: 1000,
            pvp_enabled: true,
            pvp_points_for_reward: 5,
        }
    }
}

impl AchievementBoxConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            ACHIEVEMENT_BOX_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("EnabledAchievementBox", d.enabled),
            points_for_reward: p.get_int("PointsForReward", d.points_for_reward),
            pvp_enabled: p.get_bool("EnabledAchievementPvP", d.pvp_enabled),
            pvp_points_for_reward: p.get_int("PointsForPvpReward", d.pvp_points_for_reward),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = AchievementBoxConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled && c.pvp_enabled);
        assert_eq!((c.points_for_reward, c.pvp_points_for_reward), (1000, 5));
    }
}
