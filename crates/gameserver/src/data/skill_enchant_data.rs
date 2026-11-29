//! Port of Essence's `SkillEnchantData` (`data/SkillEnchantData.xml`): the
//! star skill enchant. Each enchantable skill has a star level; each star has
//! an exp pool the player charges with items, and the chance table gives the
//! odds per enchant step (sub-levels 1001–1003).

use std::collections::HashMap;

use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};
use quick_xml::events::Event;
use tracing::info;

const FILE: &str = "data/SkillEnchantData.xml";

/// `<skills><skill id starLevel maxEnchantLevel/>` (Java `SkillEnchantHolder`).
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct SkillEnchantEntry {
    pub star_level: i32,
    pub max_enchant_level: i32,
}

/// `<stars><star level expMax expOnFail feeAdena/>` (Java `EnchantStarHolder`).
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantStar {
    pub level: i32,
    pub exp_max: i32,
    pub exp_on_fail: i32,
    pub fee_adena: i64,
}

/// `<itemsPoints><star><item id exp starLevel/>` (Java
/// `EnchantItemExpHolder`; every attribute defaults to 1).
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantItemExp {
    pub id: i32,
    pub exp: i32,
    pub star_level: i32,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SkillEnchantData {
    skills: HashMap<i32, SkillEnchantEntry>,
    stars: HashMap<i32, EnchantStar>,
    /// `<chances><chance enchantLevel chance/>`.
    chances: HashMap<i32, i32>,
    /// Star level → item id → exp.
    items: HashMap<i32, HashMap<i32, EnchantItemExp>>,
}

impl SkillEnchantData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{FILE}")) {
            data.parse_str(&content);
        }
        info!(
            "SkillEnchantData: Loaded {} enchant items.",
            data.items.len()
        );
        info!(
            "SkillEnchantData: Loaded {} skill enchants.",
            data.skills.len()
        );
        data
    }

    pub fn empty() -> Self {
        Self::default()
    }

    /// Java `getSkillEnchant(id)`.
    pub fn skill_enchant(&self, skill_id: i32) -> Option<SkillEnchantEntry> {
        self.skills.get(&skill_id).copied()
    }

    /// Java `Skill.isEnchantable()` on Essence: listed here.
    pub fn is_enchantable(&self, skill_id: i32) -> bool {
        self.skills.contains_key(&skill_id)
    }

    /// Java `getEnchantStar(level)`.
    pub fn star(&self, level: i32) -> Option<EnchantStar> {
        self.stars.get(&level).copied()
    }

    /// Java `getEnchantItem(level, id)`.
    pub fn enchant_item(&self, star_level: i32, item_id: i32) -> Option<EnchantItemExp> {
        self.items.get(&star_level)?.get(&item_id).copied()
    }

    /// Java `getEnchantItem(level)`.
    pub fn enchant_items(&self, star_level: i32) -> Option<&HashMap<i32, EnchantItemExp>> {
        self.items.get(&star_level)
    }

    /// Java `addReplacedSkillEnchant(oldId, newId)`: a replacement skill
    /// enchants like its original, unless it is listed itself.
    pub fn add_replaced(&mut self, old_id: i32, new_id: i32) {
        if self.skills.contains_key(&new_id) {
            return;
        }
        if let Some(old) = self.skills.get(&old_id).copied() {
            self.skills.insert(new_id, old);
        }
    }

    /// Java `getChanceEnchantMap(skill)`: the odds of the next step from
    /// `sub` (0 reads row 1, 1001 row 2, …), 0 past the skill's max. The
    /// unlisted skill Java would throw on reads 0.
    pub fn chance(&self, skill_id: i32, sub: i32) -> i32 {
        let enchant_level = if sub == 0 { 1 } else { sub + 1 - 1000 };
        let Some(entry) = self.skills.get(&skill_id) else {
            return 0;
        };
        if enchant_level > entry.max_enchant_level {
            return 0;
        }
        self.chances.get(&enchant_level).copied().unwrap_or(0)
    }

    #[doc(hidden)]
    pub fn insert_skill_for_test(&mut self, skill_id: i32, entry: SkillEnchantEntry) {
        self.skills.insert(skill_id, entry);
    }

    #[doc(hidden)]
    pub fn insert_star_for_test(&mut self, star: EnchantStar) {
        self.stars.insert(star.level, star);
    }

    #[doc(hidden)]
    pub fn insert_chance_for_test(&mut self, enchant_level: i32, chance: i32) {
        self.chances.insert(enchant_level, chance);
    }

    #[doc(hidden)]
    pub fn insert_item_for_test(&mut self, star_level: i32, item: EnchantItemExp) {
        self.items
            .entry(star_level)
            .or_default()
            .insert(item.id, item);
    }

    fn parse_str(&mut self, content: &str) {
        // Which section a `<star>` or `<item>` sits in.
        let mut in_items_points = false;
        let mut cur_star: Option<i32> = None;
        for event in xml::events_trimmed(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let int = |key: &str, default: i32| attr_i32(&e, key).unwrap_or(default);
                    match e.name().as_ref() {
                        "itemsPoints" => in_items_points = true,
                        "skill" => {
                            self.skills.insert(
                                int("id", 0),
                                SkillEnchantEntry {
                                    star_level: int("starLevel", 0),
                                    max_enchant_level: int("maxEnchantLevel", 0),
                                },
                            );
                        }
                        "star" if in_items_points => {
                            let level = int("level", 0);
                            // Java puts a fresh map per `<star>`.
                            self.items.insert(level, HashMap::new());
                            cur_star = Some(level);
                        }
                        "star" => {
                            let level = int("level", 0);
                            self.stars.insert(
                                level,
                                EnchantStar {
                                    level,
                                    exp_max: int("expMax", 0),
                                    exp_on_fail: int("expOnFail", 0),
                                    fee_adena: attr_str(&e, "feeAdena")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(0),
                                },
                            );
                        }
                        "chance" => {
                            self.chances
                                .insert(int("enchantLevel", 0), int("chance", 0));
                        }
                        "item" => {
                            if let Some(level) = cur_star {
                                let item = EnchantItemExp {
                                    id: int("id", 1),
                                    exp: int("exp", 1),
                                    star_level: int("starLevel", 1),
                                };
                                self.items.entry(level).or_default().insert(item.id, item);
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(e) => match e.name().as_ref() {
                    "itemsPoints" => in_items_points = false,
                    "star" => cur_star = None,
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let data =
            SkillEnchantData::load_from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/"));
        // Dance of Medusa: 3 stars, up to +3.
        let medusa = data.skill_enchant(367).expect("listed");
        assert_eq!((medusa.star_level, medusa.max_enchant_level), (3, 3));
        let star = data.star(0).expect("star 0");
        assert_eq!(
            (star.exp_max, star.exp_on_fail, star.fee_adena),
            (900_000, 90_000, 1_000_000)
        );
        // Magic Tablet: 10000 exp at star 0, 1500 at star 1.
        assert_eq!(data.enchant_item(0, 90045).map(|i| i.exp), Some(10_000));
        assert_eq!(data.enchant_item(1, 90045).map(|i| i.exp), Some(1_500));
        // The odds: +1 reads row 1 (50), +2 row 2 (30), +3 row 3 (10), past
        // the max 0.
        assert_eq!(data.chance(367, 0), 50);
        assert_eq!(data.chance(367, 1001), 30);
        assert_eq!(data.chance(367, 1002), 10);
        assert_eq!(data.chance(367, 1003), 0);
    }

    #[test]
    fn a_replacement_enchants_like_its_original() {
        let mut data = SkillEnchantData::empty();
        let entry = SkillEnchantEntry {
            star_level: 2,
            max_enchant_level: 3,
        };
        data.insert_skill_for_test(100, entry);
        data.add_replaced(100, 200);
        assert_eq!(data.skill_enchant(200).map(|e| e.star_level), Some(2));
        // An unlisted original adds nothing.
        data.add_replaced(300, 400);
        assert!(!data.is_enchantable(400));
    }
}
