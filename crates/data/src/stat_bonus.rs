//! Port of `BaseStat`'s stat-bonus table from `data/stats/statBonus.xml`.
//! Each base stat (STR/DEX/CON/INT/WIT/MEN) maps a stat value to a multiplier;
//! HP uses CON, MP uses MEN (see `MaxHpFinalizer`/`MaxMpFinalizer`).

use commons::unsigned::ToUnsigned;
use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

use crate::model::stats::BaseStat;

pub const STAT_BONUS_FILE: &str = "data/stats/statBonus.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct StatBonus {
    /// stat name → (value → bonus multiplier).
    bonus: FxHashMap<String, Vec<f64>>,
}

impl StatBonus {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }
    /// # Panics
    ///
    /// When the file cannot be read or is not well-formed XML.
    pub fn load_from(file_path: &str) -> Self {
        let content = std::fs::read_to_string(format!("{file_path}{STAT_BONUS_FILE}"))
            .unwrap_or_else(|e| panic!("StatBonus: cannot read {STAT_BONUS_FILE}: {e}"));
        let mut reader = Reader::from_str(&content);
        let mut bonus: FxHashMap<String, Vec<f64>> = FxHashMap::default();
        let mut current: Option<String> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    let name = e.name().as_ref().to_owned();
                    if name != "list" {
                        current = Some(name);
                    }
                }
                Ok(Event::Empty(e)) if e.name().as_ref() == "stat" => {
                    if let Some(stat) = &current {
                        let value: usize = crate::xml::attr_parse(&e, "value").unwrap_or(0);
                        let b = crate::xml::attr_f64(&e, "bonus").unwrap_or(1.0);
                        let arr = bonus.entry(stat.clone()).or_default();
                        if arr.len() <= value {
                            arr.resize(value + 1, 1.0);
                        }
                        arr[value] = b;
                    }
                }
                Ok(Event::End(e)) => {
                    if current.as_deref() == Some(e.name().as_ref()) {
                        current = None;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => panic!("StatBonus: parse error: {e}"),
                _ => {}
            }
        }
        info!("StatBonus: Loaded bonus tables for {} stats.", bonus.len());
        Self { bonus }
    }

    fn get(&self, stat: &str, value: i32) -> f64 {
        // Java `calcBonus`: value < 1 → 1.0; else the table entry.
        if value < 1 {
            return 1.0;
        }
        self.bonus
            .get(stat)
            .and_then(|a| a.get(value.to_usize()))
            .copied()
            .unwrap_or(1.0)
    }

    #[must_use]
    pub fn con_bonus(&self, con: i32) -> f64 {
        self.get("CON", con)
    }
    #[must_use]
    pub fn men_bonus(&self, men: i32) -> f64 {
        self.get("MEN", men)
    }
    #[must_use]
    pub fn str_bonus(&self, str_: i32) -> f64 {
        self.get("STR", str_)
    }
    #[must_use]
    pub fn dex_bonus(&self, dex: i32) -> f64 {
        self.get("DEX", dex)
    }
    #[must_use]
    pub fn int_bonus(&self, int_: i32) -> f64 {
        self.get("INT", int_)
    }
    #[must_use]
    pub fn wit_bonus(&self, wit: i32) -> f64 {
        self.get("WIT", wit)
    }

    /// Generic lookup by `BaseStat` (Java `BaseStat.calcBonus`).
    #[must_use]
    pub fn bonus(&self, stat: BaseStat, value: i32) -> f64 {
        self.get(stat.into_str(), value)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            bonus: FxHashMap::default(),
        }
    }
}
