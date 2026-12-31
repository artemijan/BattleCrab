use commons::config::{IniSection, PropertiesParser};
use commons::number::ToNumber;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraciaSeedsConfig {
    pub tiat_kills: i64,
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

impl IniSection for GraciaSeedsConfig {
    const FILE: &'static str = "config/GraciaSeeds.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            tiat_kills: p.get_long("TiatKillCountForNextState", d.tiat_kills),
            stage_2_minutes: i64::from(p.get_int("Stage2Length", d.stage_2_minutes.to_i32())),
        }
    }
}
