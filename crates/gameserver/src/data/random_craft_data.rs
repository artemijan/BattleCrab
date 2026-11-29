//! Port of `data/xml/RandomCraftData`: `data/RandomCraftExtractData.xml`'s
//! extraction points and fees, and `data/RandomCraftRewardData.xml`'s
//! rewards. Loads whatever `RandomCraftEnabled` says.
//!
//! Java quirks kept:
//! - Four rewards or fewer load none.
//! - A reward's chance is clamped to `[1e-14, 100]`.
//!
//! The rewards' draw order is the server-wide [`RandomCraftDeck`], which
//! `game_loop::character::random_craft` shuffles with the world's RNG.

use std::collections::{BTreeMap, HashMap};

use quick_xml::events::{BytesStart, Event};
use tracing::{info, warn};

use crate::data::item_data::ItemData;
use crate::data::xml;

pub const RANDOM_CRAFT_EXTRACT_FILE: &str = "data/RandomCraftExtractData.xml";
pub const RANDOM_CRAFT_REWARD_FILE: &str = "data/RandomCraftRewardData.xml";

/// `RandomCraftRewardDataHolder`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RandomCraftReward {
    pub item_id: i32,
    pub count: i64,
    pub chance: f64,
    pub announce: bool,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RandomCraftData {
    /// `EXTRACT_DATA`: item id → `(points, fee)`.
    extract: HashMap<i32, (i64, i64)>,
    /// `REWARD_DATA`, by item id.
    rewards: BTreeMap<i32, RandomCraftReward>,
}

impl RandomCraftData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let mut data = Self::default();
        for file in [RANDOM_CRAFT_EXTRACT_FILE, RANDOM_CRAFT_REWARD_FILE] {
            if let Ok(content) = std::fs::read_to_string(format!("{file_path}{file}")) {
                data.parse(&content, items);
            }
        }
        if !data.extract.is_empty() {
            info!(
                "RandomCraftData: Loaded {} extraction data.",
                data.extract.len()
            );
        }
        let count = data.rewards.len();
        if count > 4 {
            info!("RandomCraftData: Loaded {count} rewards.");
        } else if count > 0 {
            info!("RandomCraftData: Random craft rewards should be more than {count}.");
            data.rewards.clear();
        }
        data
    }

    /// Java's `forEach` reads `list/extract/item` and `list/rewards/item`.
    fn parse(&mut self, content: &str, items: &ItemData) {
        let mut path: Vec<String> = Vec::new();
        for event in xml::events(content) {
            match event {
                Event::Start(e) => {
                    self.element(&e, &path, items);
                    path.push(e.name().as_ref().to_string());
                }
                Event::Empty(e) => self.element(&e, &path, items),
                Event::End(_) => {
                    path.pop();
                }
                _ => {}
            }
        }
    }

    fn element(&mut self, e: &BytesStart, path: &[String], items: &ItemData) {
        if e.name().as_ref() != "item" {
            return;
        }
        let parents: Vec<&str> = path.iter().map(String::as_str).collect();
        let Some(item_id) = xml::attr_i32(e, "id") else {
            return;
        };
        match parents.as_slice() {
            ["list", "extract"] => {
                let points = xml::attr_i64(e, "points").unwrap_or(0);
                let fee = xml::attr_i64(e, "fee").unwrap_or(0);
                self.extract.insert(item_id, (points, fee));
            }
            ["list", "rewards"] => {
                if items.get(item_id).is_none() {
                    warn!("RandomCraftData unexisting item reward: {item_id}");
                    return;
                }
                let chance = xml::attr_f64(e, "chance").unwrap_or(100.0);
                let announce =
                    xml::attr_str(e, "announce").is_some_and(|a| a.eq_ignore_ascii_case("true"));
                self.rewards.insert(
                    item_id,
                    RandomCraftReward {
                        item_id,
                        count: xml::attr_i64(e, "count").unwrap_or(1),
                        chance: chance.clamp(0.000_000_000_000_01, 100.0),
                        announce,
                    },
                );
            }
            _ => {}
        }
    }

    /// `getRewardChance`: 0 for an item that is no reward.
    pub fn reward_chance(&self, item_id: i32) -> f64 {
        self.rewards.get(&item_id).map_or(0.0, |r| r.chance)
    }

    pub fn is_empty(&self) -> bool {
        self.rewards.is_empty()
    }

    pub fn reward(&self, item_id: i32) -> Option<&RandomCraftReward> {
        self.rewards.get(&item_id)
    }

    /// Every reward's item id, ascending.
    pub fn reward_ids(&self) -> Vec<i32> {
        self.rewards.keys().copied().collect()
    }

    /// `isAnnounce`.
    pub fn is_announce(&self, item_id: i32) -> bool {
        self.rewards.get(&item_id).is_some_and(|r| r.announce)
    }

    /// `getPoints`: 0 for an item with no extraction row.
    pub fn points(&self, item_id: i32) -> i64 {
        self.extract.get(&item_id).map_or(0, |&(points, _)| points)
    }

    /// `getFee`: 0 for an item with no extraction row.
    pub fn fee(&self, item_id: i32) -> i64 {
        self.extract.get(&item_id).map_or(0, |&(_, fee)| fee)
    }
}

/// `RandomCraftData`'s `_randomRewards` and `_randomRewardIndex`: the
/// rewards in shuffled order, walked by every player's refresh in turn and
/// reshuffled at the last one. Empty until the first draw shuffles it, where
/// Java shuffles at load.
#[derive(Debug, Default)]
pub struct RandomCraftDeck {
    pub order: Vec<i32>,
    pub index: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_files_load() {
        let items = ItemData::load_from(crate::data::DIST_GAME);
        let data = RandomCraftData::load_from(crate::data::DIST_GAME, &items);
        assert_eq!(data.points(40), 2090);
        assert_eq!(data.fee(40), 42);
        assert_eq!(data.points(57), 0);
        let baium = data.reward(92408).unwrap();
        assert_eq!((baium.count, baium.chance, baium.announce), (1, 3.0, true));
        let potions = data.reward(91912).unwrap();
        assert_eq!(
            (potions.count, potions.chance, potions.announce),
            (10_000, 100.0, false)
        );
        assert_eq!(data.reward_chance(57), 0.0);
    }

    #[test]
    fn chances_clamp_and_unknown_items_skip() {
        let items = ItemData::load_from(crate::data::DIST_GAME);
        let mut data = RandomCraftData::default();
        data.parse(
            r#"<list><rewards><item id="57" chance="200" /><item id="1" chance="0" />
               <item id="999999999" /></rewards></list>"#,
            &items,
        );
        assert_eq!(data.reward_chance(57), 100.0);
        assert_eq!(data.reward_chance(1), 0.000_000_000_000_01);
        assert!(data.reward(999_999_999).is_none());
    }
}
