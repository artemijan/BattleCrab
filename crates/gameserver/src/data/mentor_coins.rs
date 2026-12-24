//! `config/MentorCoins.xml` — the MentorGuide script's `MENTEE_COINS`: for
//! each mentee level, how many Mentee's Marks the mentor is mailed.

use crate::data::xml;
use quick_xml::events::Event;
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
        for event in xml::events(&content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "mentee" {
                continue;
            }
            let attr = |key: &str| {
                e.attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == key)
                    .and_then(|a| a.value.to_string().parse::<i32>().ok())
            };
            if let (Some(level), Some(coins)) = (attr("level"), attr("coins")) {
                out.insert(level, coins);
            }
        }
        info!("MentorGuide: Loaded {} mentee coins", out.len());
        Self(out)
    }

    pub fn get(&self, level: i32) -> Option<i32> {
        self.0.get(&level).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_shipped_table() {
        let c = MentorCoins::load_from(crate::data::DIST_GAME);
        assert_eq!(c.0.len(), 41);
        assert_eq!(c.get(10), Some(2));
        assert_eq!(c.get(55), Some(266));
        assert_eq!(c.get(11), None);
    }
}
