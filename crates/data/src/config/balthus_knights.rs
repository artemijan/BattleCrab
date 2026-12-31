//! `BalthusKnights.ini` — characters who start as Balthus Knights.

use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalthusKnightsConfig {
    /// `BalthusKnightsEnabled`: 0 for nobody, 1 for premium accounts, 2 for
    /// all.
    pub enabled: i32,
    /// `BalthusKnightsLevel`.
    pub level: i32,
}

impl Default for BalthusKnightsConfig {
    fn default() -> Self {
        Self {
            enabled: 0,
            level: 80,
        }
    }
}

impl IniSection for BalthusKnightsConfig {
    const FILE: &'static str = "config/BalthusKnights.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_int("BalthusKnightsEnabled", d.enabled),
            level: p.get_int("BalthusKnightsLevel", d.level),
        }
    }
}
