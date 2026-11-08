//! `data/CombinationItems.xml`, as Java's `CombinationItemsData` reads it:
//! the compound window's pairs (first item and enchant, second item and
//! enchant), the adena commission, the chance and the two rewards. The world
//! side is `game_loop::items::compound`.
//!
//! The list keeps file order, and both lookups take the first match, as
//! Java's loops do. A `<reward>` replaces an earlier one of the same type
//! (`EnumMap.put`).

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::xml::{self, attr_i32, attr_str};

pub const COMBINATION_ITEMS_FILE: &str = "data/CombinationItems.xml";

/// `CombinationItemReward`: an item id (0 for none), count and enchant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CombinationItemReward {
    pub id: i32,
    pub count: i32,
    pub enchant: i32,
}

/// `CombinationItem`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CombinationItem {
    pub item_one: i32,
    pub enchant_one: i32,
    pub item_two: i32,
    pub enchant_two: i32,
    pub commission: i64,
    pub chance: f32,
    pub announce: bool,
    /// `ON_SUCCESS`, `None` when the file gives none.
    pub on_success: Option<CombinationItemReward>,
    /// `ON_FAILURE`, likewise.
    pub on_failure: Option<CombinationItemReward>,
}

impl CombinationItem {
    /// `getReward(success ? ON_SUCCESS : ON_FAILURE)`.
    pub fn reward(&self, success: bool) -> Option<CombinationItemReward> {
        if success {
            self.on_success
        } else {
            self.on_failure
        }
    }
}

fn item_from(e: &quick_xml::events::BytesStart) -> CombinationItem {
    CombinationItem {
        item_one: attr_i32(e, "one").unwrap_or(0),
        enchant_one: attr_i32(e, "enchantOne").unwrap_or(0),
        item_two: attr_i32(e, "two").unwrap_or(0),
        enchant_two: attr_i32(e, "enchantTwo").unwrap_or(0),
        commission: attr_str(e, "commission")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        chance: attr_str(e, "chance")
            .and_then(|v| v.parse().ok())
            .unwrap_or(33.0),
        announce: attr_str(e, "announce").is_some_and(|v| v == "true"),
        on_success: None,
        on_failure: None,
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CombinationItemsData {
    pub items: Vec<CombinationItem>,
}

impl CombinationItemsData {
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{COMBINATION_ITEMS_FILE}")) {
            data.parse(&content, Some(item_data));
        }
        info!(
            "CombinationItemsData: Loaded {} combinations.",
            data.items.len()
        );
        data
    }

    fn parse(&mut self, content: &str, item_data: Option<&ItemData>) {
        let mut item: Option<CombinationItem> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "item" => {
                    item = Some(item_from(&e));
                }
                Event::Empty(e) if e.name().as_ref() == "item" => {
                    self.items.push(item_from(&e));
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "reward" => {
                    let Some(it) = item.as_mut() else {
                        continue;
                    };
                    let reward = CombinationItemReward {
                        id: attr_i32(&e, "id").unwrap_or(0),
                        count: attr_i32(&e, "count").unwrap_or(1),
                        enchant: attr_i32(&e, "enchant").unwrap_or(0),
                    };
                    match attr_str(&e, "type").as_deref() {
                        Some("ON_SUCCESS") => it.on_success = Some(reward),
                        Some("ON_FAILURE") => it.on_failure = Some(reward),
                        _ => {}
                    }
                    if reward.id > 0
                        && let Some(items) = item_data
                        && items.get(reward.id).is_none()
                    {
                        info!(
                            "CombinationItemsData: Could not find item with id {}",
                            reward.id
                        );
                    }
                }
                Event::End(e) if e.name().as_ref() == "item" => {
                    if let Some(it) = item.take() {
                        self.items.push(it);
                    }
                }
                _ => {}
            }
        }
    }

    /// `getItemsBySlots`: the first pair matching both items and enchants.
    pub fn by_slots(
        &self,
        first: i32,
        enchant_one: i32,
        second: i32,
        enchant_two: i32,
    ) -> Option<&CombinationItem> {
        self.items.iter().find(|i| {
            i.item_one == first
                && i.item_two == second
                && i.enchant_one == enchant_one
                && i.enchant_two == enchant_two
        })
    }

    /// `getItemsByFirstSlot(...).isEmpty()` negated: a pair starts with this
    /// item and enchant.
    pub fn has_first_slot(&self, id: i32, enchant_one: i32) -> bool {
        self.items
            .iter()
            .any(|i| i.item_one == id && i.enchant_one == enchant_one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dist file in order, with the defaults Java fills in.
    #[test]
    fn loads_the_dist_pairs_in_file_order() {
        let mut data = CombinationItemsData::default();
        let content = std::fs::read_to_string(format!(
            "{}{COMBINATION_ITEMS_FILE}",
            crate::data::DIST_GAME
        ))
        .unwrap();
        data.parse(&content, None);
        assert_eq!(data.items.len(), 1891);
        let first = &data.items[0];
        assert_eq!((first.item_one, first.item_two), (72449, 72449));
        assert_eq!((first.commission, first.chance), (1000, 70.0));
        assert_eq!(first.reward(true).unwrap().id, 72450);
        assert_eq!(first.reward(false).unwrap().id, 72449);
        assert!(data.has_first_slot(94781, 0));
        assert!(!data.has_first_slot(94781, 1));
        assert_eq!(data.by_slots(94782, 0, 94780, 0).unwrap().chance, 60.0);
        assert!(data.by_slots(94780, 0, 94782, 0).is_none());
    }

    /// The chance defaults to 33, the count to 1, and a second reward of a
    /// type replaces the first.
    #[test]
    fn defaults_and_replaced_rewards() {
        let mut data = CombinationItemsData::default();
        data.parse(
            r#"<list><item one="1" two="2" enchantTwo="3" announce="true">
                <reward id="5" type="ON_SUCCESS" enchant="2" />
                <reward id="6" count="4" type="ON_SUCCESS" />
            </item><item one="7" two="7" /></list>"#,
            None,
        );
        let item = data.by_slots(1, 0, 2, 3).unwrap();
        assert_eq!(item.chance, 33.0);
        assert!(item.announce);
        assert_eq!(
            item.reward(true),
            Some(CombinationItemReward {
                id: 6,
                count: 4,
                enchant: 0
            })
        );
        assert!(item.reward(false).is_none());
        assert!(data.by_slots(7, 0, 7, 0).is_some());
    }
}
