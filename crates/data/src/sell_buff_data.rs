//! `data/SellBuffData.xml` — the whitelist of skills a player may put in their
//! buff shop (Java `SellBuffsManager.ALLOWED_BUFFS`).
//!
//! 149 ids ship; **99 of them are learnable** from this dist's class trees, so
//! the feature is genuinely reachable rather than an off-chronicle leftover
//! (the rest are later-chronicle ISS buffs a character here cannot know).

use crate::xml;
use rustc_hash::FxHashSet;

use tracing::info;

pub const SELL_BUFF_DATA_FILE: &str = "data/SellBuffData.xml";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SellBuffData {
    allowed: FxHashSet<i32>,
}

impl SellBuffData {
    pub fn load_from(root: &str) -> Self {
        let path = format!("{root}{SELL_BUFF_DATA_FILE}");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let allowed: FxHashSet<i32> = xml::elements(&content, "skill")
            .filter_map(|e| xml::attr_i32(&e, "id"))
            .collect();
        info!("SellBuffData: Loaded {} allowed buffs.", allowed.len());
        Self { allowed }
    }

    /// Java `ALLOWED_BUFFS.contains(skill.getId())`.
    #[must_use]
    pub fn allows(&self, skill_id: i32) -> bool {
        self.allowed.contains(&skill_id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.allowed.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.allowed.is_empty()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, skill_id: i32) {
        self.allowed.insert(skill_id);
    }
}
