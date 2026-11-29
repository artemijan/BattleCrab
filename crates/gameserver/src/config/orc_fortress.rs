//! `OrcFortress.ini` (Java `OrcFortressConfig`): the Orc Fortress battle
//! (`game_loop::siege::orc_fortress`).

use commons::config::PropertiesParser;

pub const ORC_FORTRESS_CONFIG_FILE: &str = "config/OrcFortress.ini";

#[derive(Debug, Clone)]
pub struct OrcFortressConfig {
    /// `OrcFortressEnable` (Java default True): the daily battle is
    /// scheduled only with it.
    pub enabled: bool,
    /// `OrcFortressTime`, `HH:MM` (Java default 20:00; the dist sets 10:54).
    pub hour: u32,
    pub minute: u32,
}

impl Default for OrcFortressConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            hour: 20,
            minute: 0,
        }
    }
}

impl OrcFortressConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, ORC_FORTRESS_CONFIG_FILE))
    }

    /// A malformed time keeps the default, where Java's parse throws.
    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let raw = p.get_string("OrcFortressTime", "20:00");
        let (hour, minute) = raw
            .trim()
            .split_once(':')
            .and_then(|(h, m)| Some((h.parse().ok()?, m.parse().ok()?)))
            .unwrap_or((d.hour, d.minute));
        Self {
            enabled: p.get_bool("OrcFortressEnable", d.enabled),
            hour,
            minute,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = OrcFortressConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled);
        assert_eq!((c.hour, c.minute), (10, 54));
    }
}
