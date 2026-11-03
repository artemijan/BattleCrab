//! `MagicLamp.ini` (Java `MagicLampConfig`): the magic lamp
//! (`game_loop::character::magic_lamp`). Off in this dist.

use commons::config::PropertiesParser;

pub const MAGIC_LAMP_CONFIG_FILE: &str = "config/MagicLamp.ini";

#[derive(Debug, Clone)]
pub struct MagicLampConfig {
    /// `MagicLampEnabled` (False here).
    pub enabled: bool,
    /// `MagicLampMaxLevelExp` (10,000,000): the exp a full lamp holds.
    pub max_level_exp: i32,
    /// `MagicLampChargeRate` (0.1): the share of a kill's exp that charges
    /// the lamp.
    pub charge_rate: f64,
}

impl Default for MagicLampConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            max_level_exp: 10_000_000,
            charge_rate: 0.1,
        }
    }
}

impl MagicLampConfig {
    pub fn load_from(root: &str) -> Self {
        let d = Self::default();
        let p = PropertiesParser::load_rel(root, MAGIC_LAMP_CONFIG_FILE);
        // `getDouble`: read as f64, where `get_float` would round 0.1 to f32.
        let double = |key: &str, default: f64| {
            p.get_string(key, "")
                .trim()
                .parse::<f64>()
                .unwrap_or(default)
        };
        Self {
            enabled: p.get_bool("MagicLampEnabled", d.enabled),
            max_level_exp: p.get_int("MagicLampMaxLevelExp", d.max_level_exp),
            charge_rate: double("MagicLampChargeRate", d.charge_rate),
        }
    }
}
