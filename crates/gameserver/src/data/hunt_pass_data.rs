//! Port of `data/xml/HuntPassData` — `data/HuntPass.xml`, the Season Pass
//! rewards: one `(id, count)` per step on the free track and one on the
//! premium track.

use crate::data::item_data::ItemData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const HUNT_PASS_FILE: &str = "data/HuntPass.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct HuntPassData {
    rewards: Vec<(i32, i64)>,
    premium_rewards: Vec<(i32, i64)>,
}

impl HuntPassData {
    /// Java loads the file only with `EnabledHuntPass`; nothing reads it
    /// otherwise.
    pub fn load_from(file_path: &str, enabled: bool, items: &ItemData) -> Self {
        let mut data = Self::default();
        if !enabled {
            info!("HuntPassData: Disabled.");
            return data;
        }
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{HUNT_PASS_FILE}")) {
            data.parse(&content, items);
        }
        info!(
            "HuntPassData: Loaded {} HuntPass rewards.",
            data.rewards.len()
        );
        data
    }

    fn parse(&mut self, content: &str, items: &ItemData) {
        for event in xml::events(content) {
            if let Event::Start(e) | Event::Empty(e) = event
                && e.name().as_ref() == "item"
            {
                let int = |k: &str| xml::attr_i32(&e, k).unwrap_or(0);
                let id = int("id");
                // Only the free item is checked; a missing one drops the
                // whole step, the premium item with it.
                if items.get(id).is_none() {
                    info!("HuntPassData: Item with id {id} does not exist.");
                    continue;
                }
                self.rewards.push((id, i64::from(int("count"))));
                self.premium_rewards
                    .push((int("premiumId"), i64::from(int("premiumCount"))));
            }
        }
    }

    pub fn rewards(&self) -> &[(i32, i64)] {
        &self.rewards
    }

    pub fn premium_rewards(&self) -> &[(i32, i64)] {
        &self.premium_rewards
    }

    /// `getRewardsCount`.
    pub fn rewards_count(&self) -> i32 {
        self.rewards.len() as i32
    }

    /// `getPremiumRewardsCount`.
    pub fn premium_rewards_count(&self) -> i32 {
        self.premium_rewards.len() as i32
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, reward: (i32, i64), premium: (i32, i64)) {
        self.rewards.push(reward);
        self.premium_rewards.push(premium);
    }
}
