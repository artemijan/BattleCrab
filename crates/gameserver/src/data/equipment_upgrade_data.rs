//! `data/EquipmentUpgradeData.xml`, as Java's `EquipmentUpgradeData` reads
//! it: the upgrade window's recipes (an item at an enchant, materials and
//! adena, to a result item at an enchant). The world side is
//! `game_loop::items::equipment_upgrade`.
//!
//! A material whose item does not exist is dropped from the recipe with a
//! log line; a recipe whose required item does not exist is dropped.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::xml::{self, attr_i32, attr_str};

pub const EQUIPMENT_UPGRADE_FILE: &str = "data/EquipmentUpgradeData.xml";

/// `EquipmentUpgradeHolder`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EquipmentUpgrade {
    pub id: i32,
    pub required_item_id: i32,
    pub required_item_enchant: i32,
    /// `(item id, count)`, in file order.
    pub materials: Vec<(i32, i64)>,
    pub adena: i64,
    pub result_item_id: i32,
    pub result_item_enchant: i32,
    pub announce: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EquipmentUpgradeData {
    pub upgrades: HashMap<i32, EquipmentUpgrade>,
}

/// `"a,b"` as two numbers.
fn pair<T: std::str::FromStr>(v: &str) -> Option<(i32, T)> {
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

impl EquipmentUpgradeData {
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{EQUIPMENT_UPGRADE_FILE}")) {
            data.parse(&content, Some(item_data));
        }
        info!(
            "EquipmentUpgradeData: Loaded {} upgrade equipment data.",
            data.upgrades.len()
        );
        data
    }

    fn parse(&mut self, content: &str, item_data: Option<&ItemData>) {
        let exists = |id: i32| item_data.is_none_or(|items| items.get(id).is_some());
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "upgrade" {
                continue;
            }
            let Some(id) = attr_i32(&e, "id") else {
                continue;
            };
            let Some((required_item_id, required_item_enchant)) =
                attr_str(&e, "item").as_deref().and_then(pair::<i32>)
            else {
                continue;
            };
            let mut materials = Vec::new();
            for mat in attr_str(&e, "materials")
                .unwrap_or_default()
                .split(';')
                .filter(|m| !m.is_empty())
            {
                let Some((mat_id, count)) = pair::<i64>(mat) else {
                    continue;
                };
                if exists(mat_id) {
                    materials.push((mat_id, count));
                } else {
                    info!("EquipmentUpgradeData: Material item with id {mat_id} does not exist.");
                }
            }
            let Some((result_item_id, result_item_enchant)) =
                attr_str(&e, "result").as_deref().and_then(pair::<i32>)
            else {
                continue;
            };
            if !exists(required_item_id) {
                info!(
                    "EquipmentUpgradeData: Required item with id {required_item_id} does not exist."
                );
                continue;
            }
            self.upgrades.insert(
                id,
                EquipmentUpgrade {
                    id,
                    required_item_id,
                    required_item_enchant,
                    materials,
                    adena: attr_str(&e, "adena")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0),
                    result_item_id,
                    result_item_enchant,
                    announce: attr_str(&e, "announce").is_some_and(|v| v == "true"),
                },
            );
        }
    }

    /// `getUpgrade`.
    pub fn get(&self, id: i32) -> Option<&EquipmentUpgrade> {
        self.upgrades.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_recipes() {
        let mut data = EquipmentUpgradeData::default();
        let content = std::fs::read_to_string(format!(
            "{}{EQUIPMENT_UPGRADE_FILE}",
            crate::data::DIST_GAME
        ))
        .unwrap();
        data.parse(&content, None);
        assert_eq!(data.upgrades.len(), 74);
        assert_eq!(
            data.get(1),
            Some(&EquipmentUpgrade {
                id: 1,
                required_item_id: 91244,
                required_item_enchant: 5,
                materials: vec![(1459, 200)],
                adena: 2_000_000,
                result_item_id: 91245,
                result_item_enchant: 0,
                announce: false,
            })
        );
    }
}
