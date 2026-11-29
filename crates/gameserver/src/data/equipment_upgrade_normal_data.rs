//! `data/EquipmentUpgradeNormalData.xml`, as Java's
//! `EquipmentUpgradeNormalData` reads it: the normal upgrade window's
//! recipes (an item, materials, a commission and a chance, to success,
//! failure and bonus items), the commission ratio and the material
//! discounts. The world side is `game_loop::items::equipment_upgrade`.
//!
//! Java quirks kept:
//! - Each recipe's commission is `(commission / 100) * ratio` in integer
//!   arithmetic, and 0 with a ratio of 0. A ratio not set, or below 0, is
//!   100.
//! - Every recipe has all four item lists, empty when the file gives none
//!   (`isHasCategory` is true for each), so a recipe without failure items
//!   still has a failure list.
//! - The last `<upgradeItem>` counts. A recipe with none has no initial
//!   item, and the request then throws.
//!
//! The discounts are a `HashSet` of holders, whose order is their identity
//! hash; here they keep file order. The dist has none.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::xml::{self, attr_i32, attr_str};

pub const EQUIPMENT_UPGRADE_NORMAL_FILE: &str = "data/EquipmentUpgradeNormalData.xml";

/// `ItemEnchantHolder`: an item id, count and enchant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UpgradeItem {
    pub id: i32,
    pub count: i64,
    pub enchant: i32,
}

/// `EquipmentUpgradeNormalHolder`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EquipmentUpgradeNormal {
    pub id: i32,
    pub kind: i32,
    pub commission: i64,
    pub chance: f64,
    pub initial_item: Option<UpgradeItem>,
    pub materials: Vec<UpgradeItem>,
    pub on_success: Vec<UpgradeItem>,
    pub on_failure: Vec<UpgradeItem>,
    pub bonus_chance: f64,
    pub bonus: Vec<UpgradeItem>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EquipmentUpgradeNormalData {
    pub upgrades: HashMap<i32, EquipmentUpgradeNormal>,
    /// `(item id, count)`.
    pub discount: Vec<(i32, i64)>,
    /// `_commission`, the ratio.
    pub commission: i32,
}

fn item_from(e: &quick_xml::events::BytesStart) -> UpgradeItem {
    UpgradeItem {
        id: attr_i32(e, "id").unwrap_or(0),
        count: attr_str(e, "count")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        enchant: attr_i32(e, "enchantLevel").unwrap_or(0),
    }
}

/// Which list an `<item>` goes to.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Discount,
    Material,
    Success,
    Failure,
    Bonus,
}

impl EquipmentUpgradeNormalData {
    pub fn load_from(root: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) =
            std::fs::read_to_string(format!("{root}{EQUIPMENT_UPGRADE_NORMAL_FILE}"))
        {
            data.parse(&content);
        }
        if !data.upgrades.is_empty() {
            info!(
                "EquipmentUpgradeNormalData: Loaded {} upgrade-normal equipment data. Adena commission is {}.",
                data.upgrades.len(),
                data.commission
            );
        }
        if !data.discount.is_empty() {
            info!(
                "EquipmentUpgradeNormalData: Loaded {} upgrade-normal discount data.",
                data.discount.len()
            );
        }
        data
    }

    fn parse(&mut self, content: &str) {
        // Java reads the params first, then the discounts and upgrades.
        self.commission = -1;
        for event in xml::events(content) {
            if let Event::Start(e) | Event::Empty(e) = event
                && e.name().as_ref() == "params"
            {
                self.commission = attr_i32(&e, "commission").unwrap_or(0);
            }
        }
        if self.commission < 0 {
            warn!(
                "EquipmentUpgradeNormalData: Commission in file EquipmentUpgradeNormalData.xml not set or less than 0! Setting up default value - 100!"
            );
            self.commission = 100;
        }
        let ratio = i64::from(self.commission);
        let mut section = Section::None;
        let mut upgrade: Option<EquipmentUpgradeNormal> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "discount" => section = Section::Discount,
                    "upgrade" => {
                        let commission: i64 = attr_str(&e, "commission")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0);
                        upgrade = Some(EquipmentUpgradeNormal {
                            id: attr_i32(&e, "id").unwrap_or(0),
                            kind: attr_i32(&e, "type").unwrap_or(0),
                            chance: attr_str(&e, "chance")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0.0),
                            commission: if ratio == 0 {
                                0
                            } else {
                                (commission / 100) * ratio
                            },
                            ..Default::default()
                        });
                    }
                    "upgradeItem" => {
                        if let Some(u) = upgrade.as_mut() {
                            let item = item_from(&e);
                            if item.count < 0 {
                                warn!(
                                    "EquipmentUpgradeNormalData: upgradeItem -> item -> count in file EquipmentUpgradeNormalData.xml for upgrade id {} cannot be less than 0!",
                                    u.id
                                );
                            }
                            u.initial_item = Some(item);
                        }
                    }
                    "material" => section = Section::Material,
                    "successItems" => section = Section::Success,
                    "failureItems" => section = Section::Failure,
                    "bonus_items" => {
                        section = Section::Bonus;
                        if let Some(u) = upgrade.as_mut() {
                            u.bonus_chance = attr_str(&e, "chance")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(0.0);
                            if u.bonus_chance < 0.0 {
                                warn!(
                                    "EquipmentUpgradeNormalData: bonus_items -> chance in file EquipmentUpgradeNormalData.xml for upgrade id {} cannot be less than 0!",
                                    u.id
                                );
                            }
                        }
                    }
                    "item" => {
                        let item = item_from(&e);
                        match (section, upgrade.as_mut()) {
                            (Section::Discount, _) => self.discount.push((item.id, item.count)),
                            (Section::Material, Some(u)) => u.materials.push(item),
                            (Section::Success, Some(u)) => u.on_success.push(item),
                            (Section::Failure, Some(u)) => u.on_failure.push(item),
                            (Section::Bonus, Some(u)) => u.bonus.push(item),
                            _ => {}
                        }
                    }
                    _ => {}
                },
                Event::End(e) => match e.name().as_ref() {
                    "upgrade" => {
                        if let Some(u) = upgrade.take() {
                            self.upgrades.insert(u.id, u);
                        }
                        section = Section::None;
                    }
                    "discount" | "material" | "successItems" | "failureItems" | "bonus_items" => {
                        section = Section::None
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// `getUpgrade`.
    pub fn get(&self, id: i32) -> Option<&EquipmentUpgradeNormal> {
        self.upgrades.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_recipes() {
        let mut data = EquipmentUpgradeNormalData::default();
        let content = std::fs::read_to_string(format!(
            "{}{EQUIPMENT_UPGRADE_NORMAL_FILE}",
            crate::data::DIST_GAME
        ))
        .unwrap();
        data.parse(&content);
        assert_eq!(data.upgrades.len(), 1140);
        assert_eq!(data.commission, 100);
        assert!(data.discount.is_empty());
        let first = data.get(1).unwrap();
        assert_eq!(
            (first.kind, first.chance, first.commission),
            (1, 50.0, 5_000_000)
        );
        assert_eq!(
            first.initial_item,
            Some(UpgradeItem {
                id: 6660,
                count: 1,
                enchant: 0
            })
        );
        assert_eq!(first.on_success[0].id, 94383);
        assert_eq!(first.on_failure[0].id, 94208);
        assert!(first.materials.is_empty() && first.bonus.is_empty());
    }

    /// The ratio scales the commission in integer steps; a ratio of 0 makes
    /// it free, a missing one is 100.
    #[test]
    fn the_ratio_scales_the_commission() {
        let recipe = r#"<upgrade id="1" type="1" chance="5" commission="250">
            <upgradeItem id="1" count="1" enchantLevel="0" />
            <material><item id="2" count="3" enchantLevel="1" /></material>
            <bonus_items chance="7"><item id="4" count="1" /></bonus_items>
        </upgrade>"#;
        let commission = |params: &str| {
            let mut data = EquipmentUpgradeNormalData::default();
            data.parse(&format!("<list>{params}{recipe}</list>"));
            data.get(1).unwrap().commission
        };
        assert_eq!(commission(r#"<params commission="1000" />"#), 2000);
        assert_eq!(commission(r#"<params commission="0" />"#), 0);
        assert_eq!(commission(""), 200);
        let mut data = EquipmentUpgradeNormalData::default();
        data.parse(&format!(
            r#"<list><discount><item id="9" count="2" /></discount>{recipe}</list>"#
        ));
        let u = data.get(1).unwrap();
        assert_eq!(u.materials[0].enchant, 1);
        assert_eq!((u.bonus_chance, u.bonus[0].id), (7.0, 4));
        assert_eq!(data.discount, [(9, 2)]);
    }
}
