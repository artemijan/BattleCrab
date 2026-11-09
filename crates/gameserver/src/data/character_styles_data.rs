//! `data/CharacterStylesData.xml` (Java `CharacterStylesData`): the styles
//! of each category with their costs, each category's swap cost, and the
//! visual, kill effect and armor caches built from them.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::kinds::WeaponType;
use crate::data::xml::{self, attr_i32, attr_str};

pub const CHARACTER_STYLES_FILE: &str = "data/CharacterStylesData.xml";

/// `CharacterStyleCategoryType`, by client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum StyleCategory {
    AppearanceWeapon,
    KillEffect,
    ChatBackground,
    AppearanceArmor,
}

impl StyleCategory {
    /// `values()`, in declaration order.
    pub const ALL: [StyleCategory; 4] = [
        StyleCategory::AppearanceWeapon,
        StyleCategory::KillEffect,
        StyleCategory::ChatBackground,
        StyleCategory::AppearanceArmor,
    ];

    pub fn client_id(self) -> i32 {
        self as i32
    }

    /// `getByClientId`.
    pub fn by_client_id(id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.client_id() == id)
    }

    /// The enum constant's name, as Java's `+ type` writes it into the
    /// variable keys.
    pub fn name(self) -> &'static str {
        match self {
            StyleCategory::AppearanceWeapon => "APPEARANCE_WEAPON",
            StyleCategory::KillEffect => "KILL_EFFECT",
            StyleCategory::ChatBackground => "CHAT_BACKGROUND",
            StyleCategory::AppearanceArmor => "APPEARANCE_ARMOR",
        }
    }

    fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.name() == s.trim().to_ascii_uppercase())
    }
}

/// `CharacterStyleDataHolder.ActivatableItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ActivatableItem {
    pub race_id: i32,
    pub sex_id: i32,
    pub class_id: i32,
}

/// `CharacterStyleDataHolder`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CharacterStyle {
    pub style_id: i32,
    pub name: String,
    pub weapon_type: WeaponType,
    pub shift_weapon_id: i32,
    /// `(skill id, level)`; only the kill effects have one.
    pub skill: Option<(i32, i32)>,
    /// `(item id, count)`.
    pub activate_cost: Vec<(i32, i64)>,
    pub deactivate_cost: Vec<(i32, i64)>,
    pub activatable_items: Vec<ActivatableItem>,
}

impl CharacterStyle {
    /// `canUse`. Java quirk kept: a player matching an activatable entry's
    /// race, sex and class is the one refused.
    pub fn can_use(&self, race_id: i32, sex_id: i32, class_id: i32) -> bool {
        !self
            .activatable_items
            .iter()
            .any(|i| i.race_id == race_id && i.sex_id == sex_id && i.class_id == class_id)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CharacterStylesData {
    styles: HashMap<StyleCategory, Vec<CharacterStyle>>,
    swap_costs: HashMap<StyleCategory, (i32, i64)>,
    weapon_visuals: HashMap<i32, i32>,
    armor_visuals: HashMap<i32, i32>,
    kill_effects: HashMap<i32, (i32, i32)>,
}

/// One `<style>`'s attributes, per its category's holder constructor.
fn style_from(e: &quick_xml::events::BytesStart, c: StyleCategory) -> Option<CharacterStyle> {
    let style_id = attr_i32(e, "styleId")?;
    let skill_id = attr_i32(e, "skillId").unwrap_or(0);
    let skill_level = attr_i32(e, "skillLevel").unwrap_or(0);
    let shift = attr_i32(e, "shiftWeaponId").unwrap_or(0);
    Some(CharacterStyle {
        style_id,
        name: attr_str(e, "name").unwrap_or_default(),
        weapon_type: match c {
            StyleCategory::AppearanceWeapon => {
                attr_str(e, "weaponType").map_or(WeaponType::None, |w| WeaponType::from_name(&w))
            }
            _ => WeaponType::None,
        },
        shift_weapon_id: match c {
            StyleCategory::AppearanceWeapon | StyleCategory::AppearanceArmor => shift,
            _ => 0,
        },
        skill: (c == StyleCategory::KillEffect).then_some((skill_id, skill_level)),
        ..Default::default()
    })
}

impl CharacterStylesData {
    pub fn load_from(root: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{CHARACTER_STYLES_FILE}")) {
            data.parse(&content);
        }
        data.build_cache_maps();
        info!(
            "CharacterStylesData: Loaded {} Character Styles.",
            data.styles.len()
        );
        data
    }

    fn parse(&mut self, content: &str) {
        let mut category: Option<StyleCategory> = None;
        let mut style: Option<CharacterStyle> = None;
        // 0 none, 1 activateCost, 2 deactivateCost, 3 activatableItems.
        let mut section = 0;
        for event in xml::events(content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "category" => {
                    category = attr_str(&e, "type").and_then(|t| StyleCategory::from_name(&t));
                    if let Some(c) = category {
                        self.styles.entry(c).or_default();
                        let id = attr_i32(&e, "swapCostId").unwrap_or(0);
                        let count = attr_str(&e, "swapCostCount")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0i64);
                        if id > 0 && count > 0 {
                            self.swap_costs.insert(c, (id, count));
                        }
                    }
                }
                Event::End(e) if e.name().as_ref() == "category" => category = None,
                Event::Start(e) if e.name().as_ref() == "style" => {
                    if let Some(c) = category {
                        style = style_from(&e, c);
                    }
                }
                Event::Empty(e) if e.name().as_ref() == "style" => {
                    if let Some(c) = category
                        && let Some(s) = style_from(&e, c)
                    {
                        self.styles.entry(c).or_default().push(s);
                    }
                }
                Event::End(e) if e.name().as_ref() == "style" => {
                    if let (Some(c), Some(s)) = (category, style.take()) {
                        self.styles.entry(c).or_default().push(s);
                    }
                }
                Event::Start(e) => match e.name().as_ref() {
                    "activateCost" => section = 1,
                    "deactivateCost" => section = 2,
                    "activatableItems" => section = 3,
                    _ => {}
                },
                Event::End(e)
                    if matches!(
                        e.name().as_ref(),
                        "activateCost" | "deactivateCost" | "activatableItems"
                    ) =>
                {
                    section = 0;
                }
                Event::Empty(e) if e.name().as_ref() == "item" => {
                    let Some(s) = style.as_mut() else {
                        continue;
                    };
                    match section {
                        1 | 2 => {
                            let Some(id) = attr_i32(&e, "id") else {
                                continue;
                            };
                            let count = attr_str(&e, "count")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1i64);
                            if section == 1 {
                                s.activate_cost.push((id, count));
                            } else {
                                s.deactivate_cost.push((id, count));
                            }
                        }
                        3 if category == Some(StyleCategory::AppearanceArmor) => {
                            s.activatable_items.push(ActivatableItem {
                                race_id: attr_i32(&e, "raceId").unwrap_or(0),
                                sex_id: attr_i32(&e, "sexId").unwrap_or(0),
                                class_id: attr_i32(&e, "classId").unwrap_or(0),
                            });
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// `buildCacheMaps`.
    fn build_cache_maps(&mut self) {
        for (&c, list) in &self.styles {
            for s in list {
                if s.shift_weapon_id > 0 {
                    match c {
                        StyleCategory::AppearanceArmor => {
                            self.armor_visuals.insert(s.style_id, s.shift_weapon_id);
                        }
                        StyleCategory::AppearanceWeapon => {
                            self.weapon_visuals.insert(s.style_id, s.shift_weapon_id);
                        }
                        _ => {}
                    }
                }
                if c == StyleCategory::KillEffect
                    && let Some(skill) = s.skill
                {
                    self.kill_effects.insert(s.style_id, skill);
                }
            }
        }
    }

    /// `getWeaponVisualId`.
    pub fn weapon_visual_id(&self, style_id: i32) -> i32 {
        self.weapon_visuals.get(&style_id).copied().unwrap_or(0)
    }

    /// `getArmorVisualId`.
    pub fn armor_visual_id(&self, style_id: i32) -> i32 {
        self.armor_visuals.get(&style_id).copied().unwrap_or(0)
    }

    /// `getKillEffectStyleByStyleId`.
    pub fn kill_effect(&self, style_id: i32) -> Option<(i32, i32)> {
        self.kill_effects.get(&style_id).copied()
    }

    /// `getStylesByCategory`.
    pub fn styles(&self, category: StyleCategory) -> &[CharacterStyle] {
        self.styles.get(&category).map_or(&[], Vec::as_slice)
    }

    /// `getSpecificStyleByCategoryAndId`.
    pub fn style(&self, category: StyleCategory, style_id: i32) -> Option<&CharacterStyle> {
        self.styles(category)
            .iter()
            .find(|s| s.style_id == style_id)
    }

    /// `getSwapCostItemByCategory`.
    pub fn swap_cost(&self, category: StyleCategory) -> Option<(i32, i64)> {
        self.swap_costs.get(&category).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_styles() {
        let d = CharacterStylesData::load_from(crate::data::DIST_GAME);
        assert_eq!(d.styles(StyleCategory::AppearanceWeapon)[0].style_id, 1);
        let dagger = d.style(StyleCategory::AppearanceWeapon, 1).unwrap();
        assert_eq!(dagger.weapon_type, WeaponType::Dagger);
        assert_eq!(dagger.activate_cost, vec![(104682, 1), (103828, 1)]);
        assert_eq!(dagger.deactivate_cost, vec![(104682, 1)]);
        assert_eq!(d.weapon_visual_id(1), 37688);
        assert_eq!(d.swap_cost(StyleCategory::KillEffect), Some((57, 1)));
        let total: usize = StyleCategory::ALL.iter().map(|&c| d.styles(c).len()).sum();
        assert_eq!(total, 150);
    }
}
