//! `GraciaSeeds.ini` — the Seed of Destruction's stages.

use commons::config::PropertiesParser;

pub const GRACIA_SEEDS_CONFIG_FILE: &str = "config/GraciaSeeds.ini";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraciaSeedsConfig {
    /// `TiatKillCountForNextState`.
    pub tiat_kills: i64,
    /// `Stage2Length`, in minutes.
    pub stage_2_minutes: i64,
}

impl Default for GraciaSeedsConfig {
    fn default() -> Self {
        Self {
            tiat_kills: 10,
            stage_2_minutes: 720,
        }
    }
}

impl GraciaSeedsConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, GRACIA_SEEDS_CONFIG_FILE);
        let d = Self::default();
        Self {
            tiat_kills: i64::from(p.get_int("TiatKillCountForNextState", d.tiat_kills as i32)),
            stage_2_minutes: i64::from(p.get_int("Stage2Length", d.stage_2_minutes as i32)),
        }
    }
}
