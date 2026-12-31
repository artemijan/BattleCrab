//! `UndergroundColiseum.ini`.

use commons::config::{IniSection, PropertiesParser};
use commons::unsigned::ToUnsigned;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndergroundColiseumConfig {
    /// `BattleStartTime`: the cron pattern of an opening.
    pub start_time: String,
    /// `BattlePeriod`: how many hours it stays open.
    pub period_hours: i64,
    /// `AllowAnnouncements`
    pub announce: bool,
    /// `PartySize`
    pub party_size: usize,
    /// `ResurrectionTime`, in seconds.
    pub resurrection_secs: u64,
}

impl Default for UndergroundColiseumConfig {
    fn default() -> Self {
        Self {
            start_time: "0 21 * * 5,6,7".to_string(),
            period_hours: 2,
            announce: false,
            party_size: 7,
            resurrection_secs: 10,
        }
    }
}

impl IniSection for UndergroundColiseumConfig {
    const FILE: &'static str = "config/UndergroundColiseum.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            start_time: p.get_string("BattleStartTime", &d.start_time),
            period_hours: i64::from(p.get_int("BattlePeriod", d.period_hours as i32)),
            announce: p.get_bool("AllowAnnouncements", d.announce),
            party_size: p
                .get_int("PartySize", d.party_size as i32)
                .max(1)
                .to_usize(),
            resurrection_secs: p
                .get_int("ResurrectionTime", d.resurrection_secs as i32)
                .to_u64(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_party_has_someone_and_no_wait_is_negative() {
        let cfg = UndergroundColiseumConfig::from_parser(&PropertiesParser::from_content(
            "UndergroundColiseum.ini",
            "PartySize = 0\nResurrectionTime = -5\n",
        ));
        assert_eq!(cfg.party_size, 1);
        assert_eq!(cfg.resurrection_secs, 0);
    }
}
