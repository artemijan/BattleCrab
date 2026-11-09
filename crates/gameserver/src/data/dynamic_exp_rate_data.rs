//! Port of `data/xml/DynamicExpRateData` — `config/DynamicExpRates.xml`: an
//! exp and sp rate per character level. When any row differs from 1 the
//! table is enabled and replaces every other rate in a monster's reward
//! (`Npc.getExpReward` / `getSpReward`, keyed by the killer's or the party's
//! level).
//!
//! Java quirks kept:
//! - a row with both rates at 1 is skipped, so a table of only ones is
//!   disabled, as the dist's is;
//! - the rates are Java `float`s, widened to `f64` where used.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const DYNAMIC_EXP_RATES_FILE: &str = "config/DynamicExpRates.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct DynamicExpRateData {
    /// level → `(exp, sp)`; a missing level is 1.
    rates: HashMap<i32, (f32, f32)>,
}

impl DynamicExpRateData {
    pub fn load_from(file_path: &str) -> Self {
        let mut rates = HashMap::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{DYNAMIC_EXP_RATES_FILE}"))
        {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "dynamic"
                {
                    let level = xml::attr_i32(&e, "level").unwrap_or(0);
                    let rate = |k: &str| {
                        xml::attr_str(&e, k)
                            .and_then(|v| v.parse::<f32>().ok())
                            .unwrap_or(0.0)
                    };
                    let (exp, sp) = (rate("exp"), rate("sp"));
                    if exp != 1.0 || sp != 1.0 {
                        rates.insert(level, (exp, sp));
                    }
                }
            }
        }
        if !rates.is_empty() {
            info!(
                "DynamicExpRateData: Loaded dynamic rates for {} levels.",
                rates.len()
            );
        }
        Self { rates }
    }

    /// `isEnabled`.
    pub fn is_enabled(&self) -> bool {
        !self.rates.is_empty()
    }

    /// `getDynamicExpRate`.
    pub fn exp_rate(&self, level: i32) -> f64 {
        self.rates.get(&level).map_or(1.0, |r| r.0 as f64)
    }

    /// `getDynamicSpRate`.
    pub fn sp_rate(&self, level: i32) -> f64 {
        self.rates.get(&level).map_or(1.0, |r| r.1 as f64)
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, level: i32, exp: f32, sp: f32) {
        self.rates.insert(level, (exp, sp));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_table_is_all_ones_and_disabled() {
        let data = DynamicExpRateData::load_from(crate::data::DIST_GAME);
        assert!(!data.is_enabled());
        assert_eq!(data.exp_rate(40), 1.0);
    }
}
