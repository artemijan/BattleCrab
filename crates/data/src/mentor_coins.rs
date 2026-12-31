//! `config/MentorCoins.xml` — the `MentorGuide` script's `MENTEE_COINS`: for
//! each mentee level, how many Mentee's Marks the mentor is mailed.

use crate::xml;
use rustc_hash::FxHashMap;
use tracing::info;

pub const MENTOR_COINS_FILE: &str = "config/MentorCoins.xml";

/// Mentee level → coins.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MentorCoins(pub FxHashMap<i32, i32>);

impl MentorCoins {
    pub fn load_from(root: &str) -> Self {
        let Ok(content) = std::fs::read_to_string(format!("{root}{MENTOR_COINS_FILE}")) else {
            return Self::default();
        };
        let mut out = FxHashMap::default();
        for e in xml::elements(&content, "mentee") {
            let attr = |key: &str| xml::attr_i32(&e, key);
            if let (Some(level), Some(coins)) = (attr("level"), attr("coins")) {
                out.insert(level, coins);
            }
        }
        info!("MentorGuide: Loaded {} mentee coins", out.len());
        Self(out)
    }

    #[must_use]
    pub fn get(&self, level: i32) -> Option<i32> {
        self.0.get(&level).copied()
    }
}
