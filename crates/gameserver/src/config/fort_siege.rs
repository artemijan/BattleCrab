//! `config/FortSiege.ini` (Java `FortSiegeManager.load`).
//!
//! Essence has one fortress, the Orc Fortress (`fort` row 122,
//! `OrcFortess`). Its siege runs a fixed 30 minutes, so `SiegeLength` is
//! read by no reachable path. `CountDownLength` follows a barracks capture
//! that needs commanders, and the `<FortName>Commander<N>` /
//! `<FortName>Flag<N>` lists have no `OrcFortess` keys, so both are empty
//! and the commander legs of the fortress packets stay empty.
//! `JustToTerritory` has no reader in Java.
//!
//! Differences: Java's `Integer.decode` throws on a malformed value and the
//! manager fails to start; the port warns and keeps the default.

use commons::config::PropertiesParser;

pub const FORT_SIEGE_CONFIG_FILE: &str = "config/FortSiege.ini";

#[derive(Debug, Clone)]
pub struct FortSiegeConfig {
    /// `JustToTerritory`.
    pub just_to_territory: bool,
    /// `AttackerMaxClans`.
    pub attacker_max_clans: i32,
    /// `MaxFlags`: headquarters a clan may plant at the fortress.
    pub max_flags: i32,
    /// `SiegeClanMinLevel`: for the fortress skills and the flag skills.
    pub siege_clan_min_level: i32,
    /// `SiegeLength`, minutes.
    pub siege_length: i32,
    /// `CountDownLength`, minutes.
    pub count_down_length: i32,
    /// `SuspiciousMerchantRespawnDelay`, minutes.
    pub suspicious_merchant_respawn_delay: i32,
}

impl Default for FortSiegeConfig {
    fn default() -> Self {
        Self {
            just_to_territory: true,
            attacker_max_clans: 500,
            max_flags: 1,
            siege_clan_min_level: 4,
            siege_length: 60,
            count_down_length: 10,
            suspicious_merchant_respawn_delay: 180,
        }
    }
}

impl FortSiegeConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, FORT_SIEGE_CONFIG_FILE);
        let d = Self::default();
        let int = |key: &str, default: i32| {
            let raw = p.get_string(key, &default.to_string());
            java_integer_decode(&raw).unwrap_or_else(|| {
                tracing::warn!("{FORT_SIEGE_CONFIG_FILE}: {key} = {raw:?} is not a number");
                default
            })
        };
        Self {
            // `Boolean.parseBoolean`: "true" in any case, anything else false.
            just_to_territory: p
                .get_string("JustToTerritory", "true")
                .eq_ignore_ascii_case("true"),
            attacker_max_clans: int("AttackerMaxClans", d.attacker_max_clans),
            max_flags: int("MaxFlags", d.max_flags),
            siege_clan_min_level: int("SiegeClanMinLevel", d.siege_clan_min_level),
            siege_length: int("SiegeLength", d.siege_length),
            count_down_length: int("CountDownLength", d.count_down_length),
            suspicious_merchant_respawn_delay: int(
                "SuspiciousMerchantRespawnDelay",
                d.suspicious_merchant_respawn_delay,
            ),
        }
    }
}

/// Java `Integer.decode`: an optional sign, then `0x`/`0X`/`#` hex, a
/// leading `0` octal, or decimal. Java's `Properties` keeps surrounding
/// spaces out of the value but not inner ones, which fail here as there.
fn java_integer_decode(value: &str) -> Option<i32> {
    let (negative, rest) = match value.as_bytes().first() {
        Some(b'-') => (true, &value[1..]),
        Some(b'+') => (false, &value[1..]),
        _ => (false, value),
    };
    let (radix, digits) =
        if let Some(h) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
            (16, h)
        } else if let Some(h) = rest.strip_prefix('#') {
            (16, h)
        } else if rest.len() > 1 && rest.starts_with('0') {
            (8, &rest[1..])
        } else {
            (10, rest)
        };
    if digits.is_empty() || digits.starts_with(['-', '+']) {
        return None;
    }
    let magnitude = i64::from_str_radix(digits, radix).ok()?;
    i32::try_from(if negative { -magnitude } else { magnitude }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_decode_reads_like_java() {
        assert_eq!(java_integer_decode("500"), Some(500));
        assert_eq!(java_integer_decode("010"), Some(8));
        assert_eq!(java_integer_decode("0x1F"), Some(31));
        assert_eq!(java_integer_decode("#10"), Some(16));
        assert_eq!(java_integer_decode("-0"), Some(0));
        assert_eq!(java_integer_decode("-2147483648"), Some(i32::MIN));
        assert_eq!(java_integer_decode("2147483648"), None);
        assert_eq!(java_integer_decode("09"), None);
        assert_eq!(java_integer_decode("--1"), None);
        assert_eq!(java_integer_decode(""), None);
    }

    #[test]
    fn the_dist_file_loads() {
        let c = FortSiegeConfig::load_from(crate::data::DIST_GAME);
        assert!(c.just_to_territory);
        assert_eq!(
            (c.attacker_max_clans, c.max_flags, c.siege_clan_min_level),
            (500, 1, 4)
        );
        assert_eq!(
            (
                c.siege_length,
                c.count_down_length,
                c.suspicious_merchant_respawn_delay
            ),
            (60, 10, 180)
        );
    }
}
