use crate::item_data::ItemData;
use crate::item_data::kinds::CrystalType;
use crate::model::stats::Element;
use crate::xml;
use rustc_hash::FxHashMap;
use tracing::info;

pub const ELEMENTAL_ATTRIBUTE_DATA_FILE: &str = "data/ElementalAttributeData.xml";

pub const FIRST_WEAPON_BONUS: i32 = 20;
pub const NEXT_WEAPON_BONUS: i32 = 5;
pub const ARMOR_BONUS: i32 = 6;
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

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ElementalItemType {
    Stone,
    StoneSuper,
    Crystal,
    CrystalSuper,
    Jewel,
    Energy,
}

impl ElementalItemType {
    #[must_use]
    pub fn max_level(self) -> i32 {
        match self {
            Self::Stone | Self::StoneSuper => 3,
            Self::Crystal | Self::CrystalSuper => 6,
            Self::Jewel => 9,
            Self::Energy => 12,
        }
    }

    /// `None` for energy: it has no chance column and always takes.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ElementalItem {
    pub element: Element,
    pub kind: ElementalItemType,
    pub power: i32,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ElementalAttributeData {
    items: FxHashMap<i32, ElementalItem>,
}

impl ElementalAttributeData {
    #[must_use]
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let path = format!("{root}{ELEMENTAL_ATTRIBUTE_DATA_FILE}");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_str(&content, item_data)
    }

    fn parse_str(content: &str, item_data: &ItemData) -> Self {
        let mut items = FxHashMap::default();
        for e in xml::elements(content, "item") {
            let (Some(id), Some(element), Some(kind)) = (
                xml::attr_i32(&e, "id"),
                xml::attr_parse::<Element>(&e, "elemental"),
                xml::attr_parse::<ElementalItemType>(&e, "type"),
            ) else {
                continue;
            };
            if item_data.get(id).is_none() {
                info!("ElementalAttributeData: Could not find item with id {id}.");
                continue;
            }
            let power = xml::attr_i32(&e, "power").unwrap_or(0);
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

    #[must_use]
    pub fn get(&self, item_id: i32) -> Option<&ElementalItem> {
        self.items.get(&item_id)
    }

    #[must_use]
    pub fn item_element(&self, item_id: i32) -> Option<Element> {
        self.get(item_id).map(|i| i.element)
    }

    /// -1 for an item that is not a stone.
    #[must_use]
    pub fn max_element_level(&self, item_id: i32) -> i32 {
        self.get(item_id).map_or(-1, |i| i.kind.max_level())
    }

    #[must_use]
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

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_needs_an_item_and_may_leave_its_power_out() {
        let items = ItemData::with_plain_items([1, 2]);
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
