use crate::GameData;
use crate::item_data::kinds::ItemKind;
use crate::item_data::template::ItemTemplate;
use crate::model::components::stats::StatModifiers;
use crate::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use crate::model::stat_finalize::finalize;
use crate::model::stats::Element;
use commons::number::ToNumber;

/// At most one value per element, kept in insertion order: the first one is a
/// weapon's attack attribute.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ItemAttributes([Option<(Element, i32)>; 6]);

impl ItemAttributes {
    #[must_use]
    pub fn get(&self, element: Element) -> Option<i32> {
        self.iter().find(|&(e, _)| e == element).map(|(_, v)| v)
    }

    pub fn set(&mut self, element: Element, value: i32) {
        for slot in &mut self.0 {
            match slot {
                Some((e, v)) if *e == element => {
                    *v = value;
                    return;
                }
                None => {
                    *slot = Some((element, value));
                    return;
                }
                Some(_) => {}
            }
        }
    }

    pub fn remove(&mut self, element: Element) {
        let kept: Vec<_> = self.iter().filter(|&(e, _)| e != element).collect();
        *self = Self::default();
        for (e, v) in kept {
            self.set(e, v);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0[0].is_none()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    #[must_use]
    pub fn first(&self) -> Option<(Element, i32)> {
        self.0[0]
    }

    pub fn iter(&self) -> impl Iterator<Item = (Element, i32)> + '_ {
        self.0.iter().map_while(|s| *s)
    }
}

#[must_use]
pub fn attack_attribute(item: &ItemInstance, template: &ItemTemplate) -> Option<(Element, i32)> {
    if template.kind != ItemKind::Weapon {
        return None;
    }
    if template.attributes.is_empty() {
        item.attributes.first()
    } else {
        template.attributes.first()
    }
}

#[must_use]
pub fn defence_attribute(item: &ItemInstance, template: &ItemTemplate, element: Element) -> i32 {
    if template.kind != ItemKind::Armor {
        return 0;
    }
    let held = if template.attributes.is_empty() {
        &item.attributes
    } else {
        &template.attributes
    };
    held.get(element).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ItemElementBase {
    pub power: [f64; 6],
    pub res: [f64; 6],
    pub weapon: Option<Element>,
}

impl ItemElementBase {
    #[must_use]
    pub fn of(data: &GameData, inventory: &Inventory) -> Self {
        fn templated<'a>(
            data: &'a GameData,
            item: &'a ItemInstance,
        ) -> Option<(&'a ItemInstance, &'a ItemTemplate)> {
            data.item_data.get(item.item_id).map(|t| (item, t))
        }

        let mut base = Self::default();
        if let Some((weapon, t)) = inventory
            .paperdoll_item(PaperdollSlot::RHand)
            .and_then(|item| templated(data, item))
            .filter(|(_, t)| t.kind == ItemKind::Weapon)
        {
            for el in Element::ALL {
                base.power[el.index()] = f64::from(
                    weapon.attributes.get(el).unwrap_or(0) + t.attributes.get(el).unwrap_or(0),
                );
            }
            base.weapon = attack_attribute(weapon, t).map(|(el, _)| el);
        }
        for (item, t) in inventory
            .equipped_items()
            .into_iter()
            .filter_map(|item| templated(data, item))
        {
            if t.kind != ItemKind::Armor {
                continue;
            }
            for el in Element::ALL {
                base.res[el.index()] += f64::from(
                    item.attributes.get(el).unwrap_or(0) + t.attributes.get(el).unwrap_or(0),
                );
            }
        }
        base
    }
}

#[must_use]
pub fn element_value(
    mods: &StatModifiers,
    element: Element,
    defence: bool,
    template_base: f64,
) -> i32 {
    let gear = if defence {
        mods.item_elements.res[element.index()]
    } else {
        mods.item_elements.power[element.index()]
    };
    finalize(mods, element.attribute_stat(defence), gear + template_base).to_i32()
}

#[must_use]
pub fn attack_element(mods: &StatModifiers) -> Option<Element> {
    mods.item_elements
        .weapon
        .or_else(|| strongest_attack(|el| element_value(mods, el, false, 0.0)))
}

pub fn strongest_attack(value: impl Fn(Element) -> i32) -> Option<Element> {
    let mut best = None;
    let mut top = 0;
    for el in Element::ALL {
        let v = value(el);
        if v > top {
            best = Some(el);
            top = v;
        }
    }
    best
}
