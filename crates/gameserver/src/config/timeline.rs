//! `config/Custom/Timeline.ini` (Java `TimelineConfig`): the upcoming-events
//! web page (`network::web::timeline`).

use commons::config::PropertiesParser;

pub const TIMELINE_CONFIG_FILE: &str = "config/Custom/Timeline.ini";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineConfig {
    /// `EnableTimeline`.
    pub enabled: bool,
    /// `TimelineHostname`, `*` for every interface.
    pub hostname: String,
    /// `TimelinePort`.
    pub port: i32,
    /// `TimelineDays`, at least 1: the days `events.json` covers.
    pub days: i32,
    /// `TimelineWindowHours`, at least 1: the strip's width, centred on now.
    pub window_hours: i32,
    /// `TimelineShowRaidBosses`.
    pub show_raid_bosses: bool,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            hostname: "*".into(),
            port: 8090,
            days: 7,
            window_hours: 5,
            show_raid_bosses: true,
        }
    }
}

impl TimelineConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, TIMELINE_CONFIG_FILE);
        let d = Self::default();
        Self {
            enabled: p.get_bool("EnableTimeline", d.enabled),
            hostname: p.get_string("TimelineHostname", &d.hostname),
            port: p.get_int("TimelinePort", d.port),
            days: p.get_int("TimelineDays", d.days).max(1),
            window_hours: p.get_int("TimelineWindowHours", d.window_hours).max(1),
            show_raid_bosses: p.get_bool("TimelineShowRaidBosses", d.show_raid_bosses),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = TimelineConfig::load_from(crate::data::DIST_GAME);
        assert_eq!(
            c,
            TimelineConfig {
                enabled: true,
                ..TimelineConfig::default()
            }
        );
    }
}
