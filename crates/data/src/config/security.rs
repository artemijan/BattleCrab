use commons::config::{IniSection, PropertiesParser};
use commons::number::ToNumber;

#[derive(Debug, Clone)]
pub struct SecurityConfig {
    pub enable_connection_flood_protection: bool,
    pub max_connections_per_ip: i32,
    pub fast_connection_limit: i32,
    pub normal_connection_time: i64,
    pub fast_connection_time: i64,

    pub enable_packet_rate_limit: bool,
    pub max_packets_per_second: u32,

    /// 0 disables the deadline, and with it the strikes.
    pub unauthenticated_timeout_ms: u64,
    /// 0 drops but never bans.
    pub unauthenticated_strikes_before_ban: u32,
    pub unauthenticated_strike_window_ms: u64,
    /// Minutes; 0 is permanent.
    pub unauthenticated_ban_minutes: i64,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            enable_connection_flood_protection: true,
            max_connections_per_ip: 50,
            fast_connection_limit: 15,
            normal_connection_time: 700,
            fast_connection_time: 350,
            enable_packet_rate_limit: true,
            max_packets_per_second: 300,
            unauthenticated_timeout_ms: 5_000,
            unauthenticated_strikes_before_ban: 5,
            unauthenticated_strike_window_ms: 10 * 60_000,
            unauthenticated_ban_minutes: 0,
        }
    }
}

impl IniSection for SecurityConfig {
    const FILE: &'static str = "config/Security.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enable_connection_flood_protection: p.get_bool(
                "EnableConnectionFloodProtection",
                d.enable_connection_flood_protection,
            ),
            max_connections_per_ip: p.get_int("MaxConnectionsPerIP", d.max_connections_per_ip),
            fast_connection_limit: p.get_int("FastConnectionLimit", d.fast_connection_limit),
            normal_connection_time: p.get_long("NormalConnectionTime", d.normal_connection_time),
            fast_connection_time: p.get_long("FastConnectionTime", d.fast_connection_time),
            enable_packet_rate_limit: p
                .get_bool("EnablePacketRateLimit", d.enable_packet_rate_limit),
            max_packets_per_second: p.get_number("MaxPacketsPerSecond", d.max_packets_per_second),
            unauthenticated_timeout_ms: p
                .get_number("UnauthenticatedTimeout", d.unauthenticated_timeout_ms),
            unauthenticated_strikes_before_ban: p.get_number(
                "UnauthenticatedStrikesBeforeBan",
                d.unauthenticated_strikes_before_ban,
            ),
            unauthenticated_strike_window_ms: p.get_number(
                "UnauthenticatedStrikeWindow",
                d.unauthenticated_strike_window_ms,
            ),
            // Read as `i32` so that the ban's milliseconds fit an `i64`.
            unauthenticated_ban_minutes: i64::from(p.get_int(
                "UnauthenticatedBanMinutes",
                d.unauthenticated_ban_minutes.to_i32(),
            ))
            .max(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser(body: &str) -> PropertiesParser {
        PropertiesParser::from_content("Security.ini", body)
    }

    #[test]
    fn an_absent_file_leaves_the_protection_on_with_the_java_values() {
        let cfg = SecurityConfig::from_parser(&parser(""));
        assert!(cfg.enable_connection_flood_protection);
        assert!(cfg.enable_packet_rate_limit);
        assert_eq!(cfg.max_connections_per_ip, 50);
        assert_eq!(cfg.fast_connection_limit, 15);
        assert_eq!(cfg.normal_connection_time, 700);
        assert_eq!(cfg.fast_connection_time, 350);
        assert_eq!(cfg.unauthenticated_timeout_ms, 5_000);
        assert_eq!(cfg.unauthenticated_strikes_before_ban, 5);
        assert_eq!(cfg.unauthenticated_strike_window_ms, 600_000);
        assert_eq!(cfg.unauthenticated_ban_minutes, 0);
    }

    #[test]
    fn an_operator_can_turn_both_halves_off_independently() {
        let cfg = SecurityConfig::from_parser(&parser(
            "EnableConnectionFloodProtection = False\nMaxPacketsPerSecond = 1000\n",
        ));
        assert!(!cfg.enable_connection_flood_protection);
        assert!(
            cfg.enable_packet_rate_limit,
            "the packet limit has its own switch"
        );
        assert_eq!(cfg.max_packets_per_second, 1000);
    }
}
