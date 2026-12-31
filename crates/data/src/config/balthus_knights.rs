//! `BalthusKnights.ini` — characters who start as Balthus Knights.

use commons::ini_settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalthusKnightsConfig {
    /// `BalthusKnightsEnabled`: 0 for nobody, 1 for premium accounts, 2 for
    /// all.
    pub enabled: i32,
    /// `BalthusKnightsLevel`.
    pub level: i32,
}

ini_settings!(BalthusKnightsConfig, "config/BalthusKnights.ini", {
    enabled: get_int("BalthusKnightsEnabled", 0),
    level: get_int("BalthusKnightsLevel", 80),
});
