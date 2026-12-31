use rustc_hash::FxHashMap;

use commons::config::{IniSection, PropertiesParser, list_entry};

pub const DUALBOX_CHECK_CONFIG_FILE: &str = "config/Custom/DualboxCheck.ini";

#[derive(Debug, Clone, Default)]
pub struct DualboxConfig {
    pub max_players_per_ip: i32,
    pub max_olympiad_participants_per_ip: i32,
    /// 0 means unlimited, not a cap of zero.
    pub max_event_participants_per_ip: i32,
    pub count_offline_traders: bool,
    /// An additional allowance per address on top of every cap.
    pub whitelist: FxHashMap<String, i32>,
}

impl DualboxConfig {
    #[must_use]
    pub fn event_limit_for(&self, ip: &str) -> i32 {
        self.max_event_participants_per_ip + self.whitelist.get(ip).copied().unwrap_or(0)
    }
}

impl IniSection for DualboxConfig {
    const FILE: &'static str = DUALBOX_CHECK_CONFIG_FILE;

    fn from_parser(p: &PropertiesParser) -> Self {
        let whitelist = parse_whitelist(&p.get_string("DualboxCheckWhitelist", ""));
        Self {
            max_players_per_ip: p.get_int("DualboxCheckMaxPlayersPerIP", 0),
            max_olympiad_participants_per_ip: p
                .get_int("DualboxCheckMaxOlympiadParticipantsPerIP", 0),
            max_event_participants_per_ip: p.get_int("DualboxCheckMaxL2EventParticipantsPerIP", 0),
            count_offline_traders: p.get_bool("DualboxCountOfflineTraders", false),
            whitelist,
        }
    }
}

fn parse_whitelist(raw: &str) -> FxHashMap<String, i32> {
    let mut out = FxHashMap::default();
    for entry in raw.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if let Some((addr, num)) = entry.split_once(',') {
            if let Some(extra) = list_entry("DualboxCheckWhitelist", num) {
                out.insert(addr.trim().to_string(), extra);
            } else {
                tracing::warn!("DualboxCheck: invalid whitelist count in '{entry}'.");
            }
        } else {
            tracing::warn!("DualboxCheck: invalid whitelist entry '{entry}'.");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_parses_pairs_and_skips_junk() {
        let wl = parse_whitelist("127.0.0.1,2;10.0.0.5,1;bogus;10.0.0.6,x");
        assert_eq!(wl.get("127.0.0.1"), Some(&2));
        assert_eq!(wl.get("10.0.0.5"), Some(&1));
        assert!(!wl.contains_key("bogus"), "no separator → skipped");
        assert!(!wl.contains_key("10.0.0.6"), "non-numeric count → skipped");
    }

    #[test]
    fn the_whitelist_raises_the_event_cap_for_one_address() {
        let cfg = DualboxConfig {
            max_event_participants_per_ip: 1,
            whitelist: parse_whitelist("127.0.0.1,2"),
            ..Default::default()
        };
        assert_eq!(cfg.event_limit_for("127.0.0.1"), 3);
        assert_eq!(cfg.event_limit_for("8.8.8.8"), 1);
    }
}
