//! `data/CombinationItems.xml` — Java's `CombinationItemsData`: which two
//! items the compound window merges, the chance, and what each outcome gives.

use crate::xml;
use quick_xml::events::Event;
use tracing::info;

pub const COMBINATION_ITEMS_FILE: &str = "data/CombinationItems.xml";

/// `CombinationItemReward`: an item id and count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CombinationReward {
    pub item_id: i32,
    pub count: i64,
}

/// `CombinationItem`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CombinationItem {
    pub one: i32,
    pub two: i32,
    /// Percent; the roll is `nextDouble() * 100 <= chance`.
    pub chance: i32,
    pub on_success: Option<CombinationReward>,
    pub on_failure: Option<CombinationReward>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CombinationItemsData {
    /// In file order: Java's lookups take the first match.
    pub items: Vec<CombinationItem>,
}

impl CombinationItemsData {
    pub fn load_from(root: &str) -> Self {
        let content = std::fs::read_to_string(format!("{root}{COMBINATION_ITEMS_FILE}"));
        Self::parse_str(&content.unwrap_or_default())
    }

    fn parse_str(content: &str) -> Self {
        let mut items: Vec<CombinationItem> = Vec::new();
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            let attr = |key: &str| {
                e.attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == key)
                    .map(|a| a.value.to_string())
            };
            let int = |key: &str| attr(key).and_then(|v| v.parse::<i32>().ok());
            match e.name().as_ref() {
                "item" => items.push(CombinationItem {
                    one: int("one").unwrap_or(0),
                    two: int("two").unwrap_or(0),
                    chance: int("chance").unwrap_or(0),
                    on_success: None,
                    on_failure: None,
                }),
                "reward" => {
                    let (Some(item), Some(id)) = (items.last_mut(), int("id")) else {
                        continue;
                    };
                    let reward = CombinationReward {
                        item_id: id,
                        count: i64::from(int("count").unwrap_or(1)),
                    };
                    match attr("type").as_deref() {
                        Some("ON_SUCCESS") => item.on_success = Some(reward),
                        Some("ON_FAILURE") => item.on_failure = Some(reward),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        info!("CombinationItemsData: Loaded {} combinations.", items.len());
        Self { items }
    }

    /// `getItemsBySlots`.
    pub fn by_slots(&self, one: i32, two: i32) -> Option<&CombinationItem> {
        self.items.iter().find(|c| c.one == one && c.two == two)
    }

    /// `!getItemsByFirstSlot(id).isEmpty()`.
    pub fn has_first_slot(&self, one: i32) -> bool {
        self.items.iter().any(|c| c.one == one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewards_go_by_type_and_the_first_match_answers() {
        let d = CombinationItemsData::parse_str(
            r#"<list>
            <item one="1" two="2" chance="33">
                <reward id="10" type="ON_SUCCESS" />
                <reward id="11" count="4" type="ON_FAILURE" />
                <reward id="12" type="ON_SOMETHING" />
            </item>
            <item one="1" two="2" chance="99" />
            <item one="3" two="1" chance="50"><reward id="13" type="ON_SUCCESS" /></item>
            </list>"#,
        );
        let c = d.by_slots(1, 2).unwrap();
        assert_eq!(c.chance, 33);
        let reward = |item_id, count| Some(CombinationReward { item_id, count });
        assert_eq!(c.on_success, reward(10, 1), "one by default");
        assert_eq!(c.on_failure, reward(11, 4));
        assert_eq!(d.by_slots(3, 1).unwrap().on_failure, None);
        // The slots are not interchangeable.
        assert!(d.by_slots(2, 1).is_none());
        assert!(d.has_first_slot(3));
        assert!(!d.has_first_slot(2));
    }
}
