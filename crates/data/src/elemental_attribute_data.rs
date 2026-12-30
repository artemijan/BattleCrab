//! `data/ElementalAttributeData.xml` (Java `ElementalAttributeData`): the
//! attribute stones, crystals, jewels and energies, with the element each
//! adds and how far it can raise an item.

use crate::item_data::ItemData;
use crate::item_data::kinds::CrystalType;
use crate::model::stats::Element;
use crate::xml;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

pub const ELEMENTAL_ATTRIBUTE_DATA_FILE: &str = "data/ElementalAttributeData.xml";

/// `FIRST_WEAPON_BONUS`: a weapon's first stone adds 20.
pub const FIRST_WEAPON_BONUS: i32 = 20;
/// `NEXT_WEAPON_BONUS`: every later one 5.
pub const NEXT_WEAPON_BONUS: i32 = 5;
/// `ARMOR_BONUS`: an armor stone 6.
pub const ARMOR_BONUS: i32 = 6;
/// `WEAPON_VALUES`: the cap a kind of stone raises a weapon to, by its
/// `getMaxLevel` (the last entry is `Integer.MAX_VALUE`).
pub const WEAPON_VALUES: [i32; 14] = [
    0,
    25,
    75,
    150,
    175,
    225,
    300,
    325,
    375,
    450,
    475,
    525,
    600,
    i32::MAX,
];
/// `ARMOR_VALUES`, the same for armor.
pub const ARMOR_VALUES: [i32; 14] = [
    0,
    12,
    30,
    60,
    72,
    90,
    120,
    132,
    150,
    180,
    192,
    210,
    240,
    i32::MAX,
];

/// Java `ElementalItemType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ElementalItemType {
    Stone,
    StoneSuper,
    Crystal,
    CrystalSuper,
    Jewel,
    Energy,
}

impl ElementalItemType {
    fn from_xml(name: &str) -> Option<Self> {
        Some(match name {
            "STONE" => Self::Stone,
            "STONE_SUPER" => Self::StoneSuper,
            "CRYSTAL" => Self::Crystal,
            "CRYSTAL_SUPER" => Self::CrystalSuper,
            "JEWEL" => Self::Jewel,
            "ENERGY" => Self::Energy,
            _ => return None,
        })
    }

    /// `getMaxLevel`.
    pub fn max_level(self) -> i32 {
        match self {
            Self::Stone | Self::StoneSuper => 3,
            Self::Crystal | Self::CrystalSuper => 6,
            Self::Jewel => 9,
            Self::Energy => 12,
        }
    }

    /// `isSuccess`'s column: weapon then armor for stone, crystal, super
    /// stone, super crystal and jewel. Energy has none, so it always takes.
    fn chance_column(self, weapon: bool) -> Option<usize> {
        let base = match self {
            Self::Stone => 0,
            Self::Crystal => 2,
            Self::StoneSuper => 4,
            Self::CrystalSuper => 6,
            Self::Jewel => 8,
            Self::Energy => return None,
        };
        Some(if weapon { base } else { base + 1 })
    }
}

/// Java `ElementalItemHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ElementalItem {
    pub element: Element,
    pub kind: ElementalItemType,
    /// `power`, 0 when the XML gives none: the bonus is then the stock one.
    pub power: i32,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ElementalAttributeData {
    items: FxHashMap<i32, ElementalItem>,
}

impl ElementalAttributeData {
    /// Java skips an id with no item template.
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let path = format!("{root}{ELEMENTAL_ATTRIBUTE_DATA_FILE}");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_str(&content, item_data)
    }

    fn parse_str(content: &str, item_data: &ItemData) -> Self {
        let mut items = FxHashMap::default();
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "item" {
                continue;
            }
            let attr = |key: &str| {
                e.attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == key)
                    .map(|a| a.value.to_string())
            };
            let (Some(id), Some(element), Some(kind)) = (
                attr("id").and_then(|v| v.parse::<i32>().ok()),
                attr("elemental").as_deref().and_then(Element::from_xml),
                attr("type")
                    .as_deref()
                    .and_then(ElementalItemType::from_xml),
            ) else {
                continue;
            };
            if item_data.get(id).is_none() {
                info!("ElementalAttributeData: Could not find item with id {id}.");
                continue;
            }
            let power = attr("power").and_then(|v| v.parse().ok()).unwrap_or(0);
            items.insert(
                id,
                ElementalItem {
                    element,
                    kind,
                    power,
                },
            );
        }
        info!(
            "ElementalAttributeData: Loaded {} elemental attribute items.",
            items.len()
        );
        Self { items }
    }

    /// `getItemElemental`.
    pub fn get(&self, item_id: i32) -> Option<&ElementalItem> {
        self.items.get(&item_id)
    }

    /// `getItemElement`; `None` for Java's `NONE`.
    pub fn item_element(&self, item_id: i32) -> Option<Element> {
        self.get(item_id).map(|i| i.element)
    }

    /// `getMaxElementLevel`, -1 for an item that is not a stone.
    pub fn max_element_level(&self, item_id: i32) -> i32 {
        self.get(item_id).map_or(-1, |i| i.kind.max_level())
    }

    /// `isSuccess`'s chance in percent, `None` when it always takes (a grade
    /// below S, or an energy).
    pub fn chance(
        &self,
        chances: &crate::config::AttributeSystemConfig,
        grade: CrystalType,
        weapon: bool,
        stone_id: i32,
    ) -> Option<i32> {
        let row = match grade {
            CrystalType::S => 0,
            CrystalType::S80 => 1,
            CrystalType::S84 => 2,
            CrystalType::R => 3,
            CrystalType::R95 => 4,
            CrystalType::R99 => 5,
            _ => return None,
        };
        let column = self.get(stone_id)?.kind.chance_column(weapon)?;
        Some(chances.chance[row][column])
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::template::ItemTemplate;

    /// The power is 0 when a row gives none, and a row whose item does not
    /// exist is skipped.
    #[test]
    fn a_row_needs_an_item_and_may_leave_its_power_out() {
        let items = ItemData::from_templates(
            [1, 2]
                .map(|item_id| ItemTemplate {
                    item_id,
                    ..ItemTemplate::for_test()
                })
                .into(),
        );
        let data = ElementalAttributeData::parse_str(
            r#"<list>
                <item id="1" elemental="FIRE" type="STONE"/>
                <item id="2" elemental="WATER" type="JEWEL" power="7"/>
                <item id="3" elemental="WATER" type="JEWEL"/>
            </list>"#,
            &items,
        );
        let power = |id| data.get(id).map(|i| i.power);
        assert_eq!([1, 2, 3].map(power), [Some(0), Some(7), None]);
        assert_eq!([1, 2, 3].map(|id| data.max_element_level(id)), [3, 9, -1]);
        assert_eq!(data.item_element(1), Some(Element::Fire));
    }
}
