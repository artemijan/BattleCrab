//! The "die recovery by payment" block of `Player.ini` (Java
//! `PlayerConfig.RESURRECT_BY_PAYMENT_*`): the death window's free
//! resurrections a day and its two paid ones, L2 coins above and adena below
//! (`game_loop::combat::death::payment`).

use std::collections::BTreeMap;

use commons::config::PropertiesParser;

pub const RESURRECT_BY_PAYMENT_CONFIG_FILE: &str = super::character::CHARACTER_CONFIG_FILE;

/// `ResurrectByPaymentHolder`: what the nth resurrection of the day costs and
/// the share of the lost exp it gives back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResurrectPrice {
    pub amount: i32,
    pub percent: f64,
}

/// Level → the day's resurrection count → its price.
pub type ResurrectPrices = BTreeMap<i32, BTreeMap<i32, ResurrectPrice>>;

#[derive(Debug, Clone)]
pub struct ResurrectByPaymentConfig {
    /// `EnabledResurrectByPay` (True).
    pub enabled: bool,
    /// `MaxFreeResurrectionsByDay` (2 here, Java's default 0).
    pub max_free_times: i32,
    /// `FirstResurrectItemID` (91663, the L2 coin) and `FirstResurrectList`.
    pub first_item: i32,
    pub first_values: ResurrectPrices,
    /// `SecondResurrectItemID` (57, adena) and `SecondResurrectList`.
    pub second_item: i32,
    pub second_values: ResurrectPrices,
}

impl Default for ResurrectByPaymentConfig {
    /// Java's defaults: on, but with no free resurrections, no items and no
    /// prices.
    fn default() -> Self {
        Self {
            enabled: true,
            max_free_times: 0,
            first_item: 0,
            first_values: BTreeMap::new(),
            second_item: 0,
            second_values: BTreeMap::new(),
        }
    }
}

/// `String.split`: Java drops the trailing empty pieces, except of an empty
/// string, which splits into one empty piece.
fn java_split(s: &str, sep: char) -> Vec<&str> {
    if s.is_empty() {
        return vec![""];
    }
    let mut parts: Vec<&str> = s.split(sep).collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

/// `level:times,count,percent/times,count,percent;…`, parsed as Java does:
/// a level without exactly one `:` and a price with fewer than three values
/// are skipped with a warning, as is a value that does not parse.
fn parse_prices(key: &str, raw: &str) -> ResurrectPrices {
    let mut out = ResurrectPrices::new();
    for time_data in java_split(raw, ';') {
        let time_split = java_split(time_data, ':');
        if time_split.len() != 2 {
            tracing::warn!(
                "[{key}]: invalid config property -> Level data cannot be parsed. Looking like not exist {}",
                time_split[0]
            );
            continue;
        }
        let mut prices = BTreeMap::new();
        for data in java_split(time_split[1], '/') {
            let data = data.replace(' ', "");
            let values = java_split(&data, ',');
            if values.len() < 3 {
                tracing::warn!(
                    "[{key}]: invalid config property -> Times data cannot be parsed. Looking like not exist {}",
                    time_split[0]
                );
                continue;
            }
            match (
                values[0].parse::<i32>(),
                values[1].parse::<i32>(),
                values[2].parse::<f64>(),
            ) {
                (Ok(time), Ok(amount), Ok(percent)) => {
                    prices.insert(time, ResurrectPrice { amount, percent });
                }
                _ => tracing::warn!(
                    "[{key}]: invalid config property -> Times data cannot be parsed. Look on exception {}",
                    time_split[0]
                ),
            }
        }
        // Java's `Integer.parseInt` here throws out of the whole load.
        if let Ok(level) = time_split[0].parse::<i32>() {
            out.insert(level, prices);
        }
    }
    out
}

impl ResurrectByPaymentConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            RESURRECT_BY_PAYMENT_CONFIG_FILE,
        ))
    }

    /// Java reads the rest only with the block on.
    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let enabled = p.get_bool("EnabledResurrectByPay", d.enabled);
        if !enabled {
            return Self { enabled, ..d };
        }
        Self {
            enabled,
            max_free_times: p.get_int("MaxFreeResurrectionsByDay", d.max_free_times),
            first_item: p.get_int("FirstResurrectItemID", d.first_item),
            first_values: parse_prices(
                "FirstResurrectList",
                &p.get_string("FirstResurrectList", ""),
            ),
            second_item: p.get_int("SecondResurrectItemID", d.second_item),
            second_values: parse_prices(
                "SecondResurrectList",
                &p.get_string("SecondResurrectList", ""),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = ResurrectByPaymentConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled);
        assert_eq!(
            (c.max_free_times, c.first_item, c.second_item),
            (2, 91663, 57)
        );
        let levels = |m: &ResurrectPrices| m.keys().copied().collect::<Vec<_>>();
        assert_eq!(levels(&c.first_values), [60, 75, 79, 81, 84, 86, 88, 90]);
        assert_eq!(levels(&c.second_values), levels(&c.first_values));
        assert_eq!(
            c.first_values[&86][&5],
            ResurrectPrice {
                amount: 80,
                percent: 100.0
            }
        );
        assert_eq!(c.second_values[&60].len(), 7);
        assert_eq!(
            c.second_values[&81][&3],
            ResurrectPrice {
                amount: 30000,
                percent: 90.0
            }
        );
    }

    #[test]
    fn bad_entries_are_skipped() {
        let m = parse_prices("K", "60:3,1/4,2,50.0;x;70:3,a,1.0;");
        assert_eq!(m.len(), 2);
        assert_eq!(m[&60].keys().copied().collect::<Vec<_>>(), [4]);
        assert!(m[&70].is_empty());
    }
}
