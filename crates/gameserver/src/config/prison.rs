//! `Prison.ini` (Java `PrisonConfig`): the Underground Labyrinth prison
//! (`game_loop::character::prison`).

use commons::config::PropertiesParser;

pub const PRISON_CONFIG_FILE: &str = "config/Prison.ini";

#[derive(Debug, Clone)]
pub struct PrisonConfig {
    /// `Enable` (Java default False; the dist sets True): sentencing, the
    /// login restore and the shutdown store happen only with it.
    pub enabled: bool,
    /// `ReputationForZone1` (-150,000).
    pub reputation_zone1: i64,
    /// `PKsForZone1` and `PKsForZone2` (Java defaults 1 and 50; the dist
    /// sets 500 and 1,500).
    pub pk_zone1: i32,
    pub pk_zone2: i32,
    /// `SentenceTimeZone1` and `…Zone2`, minutes in the file, ms here.
    pub sentence_zone1: i64,
    pub sentence_zone2: i64,
    /// `EntranceLocZone1`/`2` and `ReleaseLocZone1`/`2`.
    pub entrance_zone1: (i32, i32, i32),
    pub entrance_zone2: (i32, i32, i32),
    pub release_zone1: (i32, i32, i32),
    pub release_zone2: (i32, i32, i32),
    /// `MarkReleaseAmount` (100) and `LCoinReleaseAmount` (10,000): the
    /// guide's prices.
    pub mark_release_amount: i32,
    pub lcoin_release_amount: i64,
    /// `RepPointsReceivedByZone1`/`2` (100, 200): the reputation set at
    /// release.
    pub rep_points_zone1: i32,
    pub rep_points_zone2: i32,
    /// `BailZone1`/`2` and `DonationBailZone1`/`2`: `(item id, count)`.
    pub bail_zone1: (i32, i64),
    pub bail_zone2: (i32, i64),
    pub donation_bail_zone1: (i32, i64),
    pub donation_bail_zone2: (i32, i64),
}

impl Default for PrisonConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            reputation_zone1: -150_000,
            pk_zone1: 1,
            pk_zone2: 50,
            sentence_zone1: 1440 * 60_000,
            sentence_zone2: 4320 * 60_000,
            entrance_zone1: (-77998, -52649, -11494),
            entrance_zone2: (-77998, -52649, -11494),
            release_zone1: (83401, 148645, -3380),
            release_zone2: (83401, 148645, -3380),
            mark_release_amount: 100,
            lcoin_release_amount: 10_000,
            rep_points_zone1: 100,
            rep_points_zone2: 200,
            bail_zone1: (57, 2_000_000),
            bail_zone2: (82402, 108),
            donation_bail_zone1: (57, 1_000_000_000),
            donation_bail_zone2: (57, 1_500_000_000),
        }
    }
}

/// `x,y,z`; the default for a malformed value, where Java's parse throws.
fn loc(p: &PropertiesParser, key: &str, default: (i32, i32, i32)) -> (i32, i32, i32) {
    let raw = p.get_string(key, "");
    let parts: Vec<i32> = raw
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    match parts.as_slice() {
        [x, y, z, ..] => (*x, *y, *z),
        _ => default,
    }
}

/// `id,count`; the default for a malformed value.
fn holder(p: &PropertiesParser, key: &str, default: (i32, i64)) -> (i32, i64) {
    let raw = p.get_string(key, "");
    let mut parts = raw.split(',');
    match (
        parts.next().and_then(|v| v.trim().parse().ok()),
        parts.next().and_then(|v| v.trim().parse().ok()),
    ) {
        (Some(id), Some(count)) => (id, count),
        _ => default,
    }
}

impl PrisonConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, PRISON_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("Enable", d.enabled),
            reputation_zone1: p.get_long("ReputationForZone1", d.reputation_zone1),
            pk_zone1: p.get_int("PKsForZone1", d.pk_zone1),
            pk_zone2: p.get_int("PKsForZone2", d.pk_zone2),
            sentence_zone1: p.get_long("SentenceTimeZone1", 1440) * 60_000,
            sentence_zone2: p.get_long("SentenceTimeZone2", 4320) * 60_000,
            entrance_zone1: loc(p, "EntranceLocZone1", d.entrance_zone1),
            entrance_zone2: loc(p, "EntranceLocZone2", d.entrance_zone2),
            release_zone1: loc(p, "ReleaseLocZone1", d.release_zone1),
            release_zone2: loc(p, "ReleaseLocZone2", d.release_zone2),
            mark_release_amount: p.get_int("MarkReleaseAmount", d.mark_release_amount),
            lcoin_release_amount: p.get_long("LCoinReleaseAmount", d.lcoin_release_amount),
            rep_points_zone1: p.get_int("RepPointsReceivedByZone1", d.rep_points_zone1),
            rep_points_zone2: p.get_int("RepPointsReceivedByZone2", d.rep_points_zone2),
            bail_zone1: holder(p, "BailZone1", d.bail_zone1),
            bail_zone2: holder(p, "BailZone2", d.bail_zone2),
            donation_bail_zone1: holder(p, "DonationBailZone1", d.donation_bail_zone1),
            donation_bail_zone2: holder(p, "DonationBailZone2", d.donation_bail_zone2),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = PrisonConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled);
        assert_eq!(
            (c.reputation_zone1, c.pk_zone1, c.pk_zone2),
            (-150_000, 500, 1500)
        );
        assert_eq!(
            (c.sentence_zone1, c.sentence_zone2),
            (86_400_000, 259_200_000)
        );
        assert_eq!(c.entrance_zone1, (-77998, -52649, -11494));
        assert_eq!(c.release_zone2, (-81602, -49469, -10356));
        assert_eq!((c.rep_points_zone1, c.rep_points_zone2), (100, 200));
        assert_eq!(c.donation_bail_zone2, (57, 1_500_000_000));
        assert_eq!(
            (c.mark_release_amount, c.lcoin_release_amount),
            (100, 10_000)
        );
    }
}
