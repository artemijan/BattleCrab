//! `RelicSystem.ini` (Java `RelicSystemConfig`): the relic (doll) window
//! (`game_loop::character::relics`). The ini's `RelicCompoundAnnounce` is
//! read by nothing in Java.

use commons::config::PropertiesParser;

pub const RELIC_SYSTEM_CONFIG_FILE: &str = "config/RelicSystem.ini";

#[derive(Debug, Clone)]
pub struct RelicSystemConfig {
    /// `RelicSystemEnabled` (True): the relic and relic collection data load
    /// only with it, and `EnterWorld` sends the two lists only with it.
    pub enabled: bool,
    /// `RelicSystemDebugEnabled` (False): the chat lines Java prints along.
    pub debug: bool,
    /// `RelicSummonAnnounce` (True) and `RelicAnnounceOnlyABGrade` (False
    /// here, Java's default True): a summoned relic is announced to everyone
    /// online only with the first on and the second off.
    pub summon_announce: bool,
    pub announce_only_a_b_grade: bool,
    /// `RelicUnconfirmedListLimit` (100).
    pub unconfirmed_list_limit: i32,
    /// `RelicUnconfirmedTimeLimit` (7), read by nothing.
    pub unconfirmed_time_limit: i32,
    /// `RelicGuaranteedCompoundLimit` (11): the guaranteed compounds 165
    /// points buy.
    pub guaranteed_compound_limit: i32,
}

impl Default for RelicSystemConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            debug: false,
            summon_announce: true,
            announce_only_a_b_grade: true,
            unconfirmed_list_limit: 100,
            unconfirmed_time_limit: 7,
            guaranteed_compound_limit: 11,
        }
    }
}

impl RelicSystemConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, RELIC_SYSTEM_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("RelicSystemEnabled", d.enabled),
            debug: p.get_bool("RelicSystemDebugEnabled", d.debug),
            summon_announce: p.get_bool("RelicSummonAnnounce", d.summon_announce),
            announce_only_a_b_grade: p
                .get_bool("RelicAnnounceOnlyABGrade", d.announce_only_a_b_grade),
            unconfirmed_list_limit: p
                .get_int("RelicUnconfirmedListLimit", d.unconfirmed_list_limit),
            unconfirmed_time_limit: p
                .get_int("RelicUnconfirmedTimeLimit", d.unconfirmed_time_limit),
            guaranteed_compound_limit: p
                .get_int("RelicGuaranteedCompoundLimit", d.guaranteed_compound_limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = RelicSystemConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled && c.summon_announce && !c.announce_only_a_b_grade && !c.debug);
        assert_eq!(
            (c.unconfirmed_list_limit, c.guaranteed_compound_limit),
            (100, 11)
        );
    }
}
