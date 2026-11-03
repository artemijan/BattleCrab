//! Port of `data/xml/RelicData` and `RelicCollectionData`: the relics
//! (dolls) of `data/RelicData.xml` with their summon categories, enchant and
//! compound fees, and the relic collections of `data/RelicCollectionData.xml`.
//! Both load only with `RelicSystemEnabled`.
//!
//! Java keeps the relics and the collections in hash maps keyed by id; the
//! ids are small enough that those iterate in id order, which the maps here
//! keep. The active summon categories are a hash set of holders in Java,
//! iterated in no fixed order; here they keep the file's. Collection 74 is
//! in the file three times: the last one stays, as in Java's map.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use tracing::{error, info};

use crate::data::xml;

pub const RELIC_FILE: &str = "data/RelicData.xml";
pub const RELIC_COLLECTION_FILE: &str = "data/RelicCollectionData.xml";

/// `MAX_ACTIVE_CATEGORIES`: the client shows two summon categories.
const MAX_ACTIVE_CATEGORIES: usize = 2;

/// `RelicGrade`, by ordinal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum RelicGrade {
    None,
    Common,
    Enhanced,
    Superior,
    Rare,
    Heroic,
    Legendary,
    Mythic,
    Max,
}

impl RelicGrade {
    /// `RelicGrade.values()`.
    pub const ALL: [RelicGrade; 9] = [
        RelicGrade::None,
        RelicGrade::Common,
        RelicGrade::Enhanced,
        RelicGrade::Superior,
        RelicGrade::Rare,
        RelicGrade::Heroic,
        RelicGrade::Legendary,
        RelicGrade::Mythic,
        RelicGrade::Max,
    ];

    /// `values()[ordinal]`; `None` past the end, where Java throws.
    pub fn from_ordinal(ordinal: i32) -> Option<Self> {
        usize::try_from(ordinal)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    pub fn ordinal(self) -> i32 {
        self as i32
    }

    /// `RelicGrade.valueOf`.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "NONE" => Self::None,
            "COMMON" => Self::Common,
            "ENHANCED" => Self::Enhanced,
            "SUPERIOR" => Self::Superior,
            "RARE" => Self::Rare,
            "HEROIC" => Self::Heroic,
            "LEGENDARY" => Self::Legendary,
            "MYTHIC" => Self::Mythic,
            "MAX" => Self::Max,
            _ => return None,
        })
    }
}

/// `RelicEnchantHolder`: a relic's skill and combat power at an enchant
/// level.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RelicEnchant {
    pub level: i32,
    pub skill_id: i32,
    pub skill_level: i32,
    pub combat_power: i32,
}

/// `RelicDataHolder`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Relic {
    pub id: i32,
    pub name: String,
    /// `baseRelicId`: the family, whose best member's skill the owner has.
    pub parent_id: i32,
    pub grade: RelicGrade,
    pub summon_chance: i64,
    pub enchants: Vec<RelicEnchant>,
    pub compound_chance_modifier: f32,
    pub compound_up_grade_chance_modifier: f32,
}

impl Relic {
    /// `getEnchantHolderByEnchant`: the level's row, else the first.
    pub fn enchant(&self, level: i32) -> Option<&RelicEnchant> {
        self.enchants
            .iter()
            .find(|e| e.level == level)
            .or(self.enchants.first())
    }
}

/// `RelicSummonCategoryHolder`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SummonCategory {
    pub id: i32,
    pub price_id: i32,
    pub price_count: i64,
    pub summon_count: i32,
}

/// `RelicCollectionDataHolder`: `relics` are `(relic id, enchant level)` in
/// file order.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RelicCollection {
    pub id: i32,
    pub name: String,
    pub option_id: i32,
    pub category: i32,
    pub complete_count: i32,
    pub combat_power: i32,
    pub relics: Vec<(i32, i32)>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RelicData {
    relics: BTreeMap<i32, Relic>,
    summon_categories: BTreeMap<i32, SummonCategory>,
    /// The `active` categories, at most two, in file order.
    active_categories: Vec<i32>,
    /// `ENCHANT_FEE_HOLDER`: `None` until an `enchantFee` row, as Java's
    /// null.
    pub enchant_fee: Option<(i32, i64)>,
    /// `ENCHANT_CHANCES`, by ingredient count less one.
    pub enchant_chances: Vec<i32>,
    /// `GRADE_COMPOUND_FEES`.
    compound_fees: BTreeMap<RelicGrade, (i32, i64)>,
    collections: BTreeMap<i32, RelicCollection>,
}

impl RelicData {
    /// Both files, or nothing with the system off.
    pub fn load_from(file_path: &str, enabled: bool) -> Self {
        let mut data = Self::default();
        if enabled && let Ok(content) = std::fs::read_to_string(format!("{file_path}{RELIC_FILE}"))
        {
            data.parse_relics(&content);
        }
        if data.relics.is_empty() {
            info!("RelicData: System is disabled.");
        } else {
            info!("RelicData: Loaded {} relics.", data.relics.len());
        }
        if enabled
            && let Ok(content) =
                std::fs::read_to_string(format!("{file_path}{RELIC_COLLECTION_FILE}"))
        {
            data.parse_collections(&content);
        }
        if data.collections.is_empty() {
            info!("RelicCollectionData: System is disabled.");
        } else {
            info!(
                "RelicCollectionData: Loaded {} relic collections.",
                data.collections.len()
            );
        }
        data
    }

    fn parse_relics(&mut self, content: &str) {
        let mut current: Option<Relic> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "summonCategory" => {
                    let (Some(id), Some(price_id), Some(price_count), Some(summon_count)) = (
                        xml::attr_i32(&e, "id"),
                        xml::attr_i32(&e, "priceId"),
                        xml::attr_i64(&e, "amount"),
                        xml::attr_i32(&e, "summonCount"),
                    ) else {
                        continue;
                    };
                    self.summon_categories.insert(
                        id,
                        SummonCategory {
                            id,
                            price_id,
                            price_count,
                            summon_count,
                        },
                    );
                    if attr_bool(&e, "active")
                        && self.active_categories.len() < MAX_ACTIVE_CATEGORIES
                        && !self.active_categories.contains(&id)
                    {
                        self.active_categories.push(id);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "enchantFee" => {
                    self.enchant_fee = Some((
                        xml::attr_i32(&e, "feeItemId").unwrap_or(57),
                        xml::attr_i64(&e, "feeCount").unwrap_or(100),
                    ));
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "enchantData" => {
                    let chances = xml::attr_str(&e, "chancePerIngredients").unwrap_or_default();
                    self.enchant_chances.extend(
                        chances
                            .split(',')
                            .filter_map(|c| c.trim().parse::<i32>().ok()),
                    );
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "combineCategory" => {
                    let Some(grade) =
                        xml::attr_str(&e, "grade").and_then(|g| RelicGrade::parse(&g))
                    else {
                        continue;
                    };
                    self.compound_fees.insert(
                        grade,
                        (
                            xml::attr_i32(&e, "feeItemId").unwrap_or(57),
                            xml::attr_i64(&e, "feeCount").unwrap_or(100),
                        ),
                    );
                }
                Event::Start(e) if e.name().as_ref() == "relic" => current = relic_of(&e),
                Event::Empty(e) if e.name().as_ref() == "relic" => {
                    if let Some(relic) = relic_of(&e) {
                        self.relics.insert(relic.id, relic);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "relicStat" => {
                    let Some(relic) = &mut current else {
                        continue;
                    };
                    relic.enchants.push(RelicEnchant {
                        level: xml::attr_i32(&e, "enchantLevel").unwrap_or(0),
                        skill_id: xml::attr_i32(&e, "skillId").unwrap_or(0),
                        skill_level: xml::attr_i32(&e, "skillLevel").unwrap_or(0),
                        combat_power: xml::attr_i32(&e, "combatPower").unwrap_or(0),
                    });
                }
                Event::End(e) if e.name().as_ref() == "relic" => {
                    if let Some(relic) = current.take() {
                        self.relics.insert(relic.id, relic);
                    }
                }
                _ => {}
            }
        }
    }

    fn parse_collections(&mut self, content: &str) {
        let mut current: Option<RelicCollection> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "relicCollection" => {
                    current = collection_of(&e);
                }
                Event::Empty(e) if e.name().as_ref() == "relicCollection" => {
                    if let Some(collection) = collection_of(&e) {
                        self.collections.insert(collection.id, collection);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "relic" => {
                    let (Some(collection), Some(id)) = (&mut current, xml::attr_i32(&e, "id"))
                    else {
                        continue;
                    };
                    if !self.relics.contains_key(&id) {
                        error!(
                            "RelicCollectionData: Relic null for relicId: {id} relics collection item: {}",
                            collection.id
                        );
                        continue;
                    }
                    collection
                        .relics
                        .push((id, xml::attr_i32(&e, "enchantLevel").unwrap_or(0)));
                }
                Event::End(e) if e.name().as_ref() == "relicCollection" => {
                    if let Some(collection) = current.take() {
                        self.collections.insert(collection.id, collection);
                    }
                }
                _ => {}
            }
        }
    }

    /// `getRelic`.
    pub fn get(&self, id: i32) -> Option<&Relic> {
        self.relics.get(&id)
    }

    /// `getRelics`, by id.
    pub fn all(&self) -> impl Iterator<Item = &Relic> {
        self.relics.values()
    }

    /// `getRelicsByGrade`, by id; empty where Java's map has no entry.
    pub fn by_grade(&self, grade: RelicGrade) -> impl Iterator<Item = &Relic> {
        self.relics.values().filter(move |r| r.grade == grade)
    }

    /// `getRelicSummonCategory`.
    pub fn summon_category(&self, id: i32) -> Option<&SummonCategory> {
        self.summon_categories.get(&id)
    }

    /// `getRelicActiveCategories`, sorted by id as `ExRelicsSummonList`
    /// sorts them.
    pub fn active_category_ids(&self) -> Vec<i32> {
        let mut ids = self.active_categories.clone();
        ids.sort_unstable();
        ids
    }

    /// `getCompoundFeeHolderByGrade`.
    pub fn compound_fee(&self, grade: RelicGrade) -> Option<(i32, i64)> {
        self.compound_fees.get(&grade).copied()
    }

    /// `getRelicCollection`.
    pub fn collection(&self, id: i32) -> Option<&RelicCollection> {
        self.collections.get(&id)
    }

    /// `getRelicCollections`, by id.
    pub fn collections(&self) -> impl Iterator<Item = &RelicCollection> {
        self.collections.values()
    }

    /// `calculateCompoundChance`: the relic's weight among a compound of
    /// `grade`, rounded half up to four places of a 100,000,000th.
    pub fn compound_chance(&self, relic_id: i32, grade: RelicGrade) -> i64 {
        let Some(relic) = self.get(relic_id) else {
            return 0;
        };
        let div = if relic.grade == grade {
            relic.compound_chance_modifier
        } else {
            relic.compound_up_grade_chance_modifier
        };
        let combine_chance = if relic.summon_chance == 0 {
            if relic.grade == grade {
                1_000_000_000
            } else {
                100_000_000
            }
        } else {
            relic.summon_chance
        };
        // `(combineChance / div) / 100000000f` in float, then `new
        // BigDecimal(float)`, which takes the float's exact value.
        // `setScale(4, HALF_UP)`, then times 100,000,000.
        let ratio = (combine_chance as f32 / div) / 100_000_000f32;
        (f64::from(ratio) * 10_000.0 + 0.5).floor() as i64 * 10_000
    }
}

/// `parseBoolean`: "true" in any case.
fn attr_bool(e: &BytesStart, key: &str) -> bool {
    xml::attr_str(e, key).is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn attr_f32(e: &BytesStart, key: &str, default: f32) -> f32 {
    xml::attr_str(e, key)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn relic_of(e: &BytesStart) -> Option<Relic> {
    Some(Relic {
        id: xml::attr_i32(e, "id")?,
        name: xml::attr_str(e, "name").unwrap_or_default(),
        parent_id: xml::attr_i32(e, "baseRelicId")?,
        grade: RelicGrade::parse(&xml::attr_str(e, "grade")?)?,
        summon_chance: xml::attr_i64(e, "summonChance")?,
        enchants: Vec::new(),
        compound_chance_modifier: attr_f32(e, "compoundChanceModifier", 3.3),
        compound_up_grade_chance_modifier: attr_f32(e, "compoundUpGradeChanceModifier", 3.3),
    })
}

fn collection_of(e: &BytesStart) -> Option<RelicCollection> {
    Some(RelicCollection {
        id: xml::attr_i32(e, "id")?,
        name: xml::attr_str(e, "name").unwrap_or_default(),
        option_id: xml::attr_i32(e, "optionId")?,
        category: xml::attr_i32(e, "category")?,
        complete_count: xml::attr_i32(e, "completeCount")?,
        combat_power: xml::attr_i32(e, "combatPower").unwrap_or(0),
        relics: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_relics_and_collections_load() {
        let data = RelicData::load_from(crate::data::DIST_GAME, true);
        assert_eq!(data.all().count(), 181);
        // Id 74 is in the file three times; the last one stays, as in Java.
        assert_eq!(data.collections().count(), 90);
        assert_eq!(data.active_category_ids(), [1, 2]);
        assert_eq!(
            data.summon_category(2),
            Some(&SummonCategory {
                id: 2,
                price_id: 91663,
                price_count: 2000,
                summon_count: 11
            })
        );
        assert_eq!(data.enchant_fee, Some((57, 200_000_000)));
        assert_eq!(data.enchant_chances, [10, 20, 30, 50]);
        assert_eq!(
            data.compound_fee(RelicGrade::Heroic),
            Some((57, 10_000_000))
        );
        assert_eq!(data.compound_fee(RelicGrade::Mythic), None);
        let molrang = data.get(133).unwrap();
        assert_eq!(
            (molrang.parent_id, molrang.grade, molrang.summon_chance),
            (1, RelicGrade::Superior, 33_250_000)
        );
        assert_eq!(
            molrang.enchant(7),
            Some(&RelicEnchant {
                level: 0,
                skill_id: 50702,
                skill_level: 3,
                combat_power: 2
            })
        );
        let idols = data.collection(1).unwrap();
        assert_eq!(
            (idols.option_id, idols.category, idols.complete_count),
            (96595, 1, 6)
        );
        assert_eq!(idols.relics[4], (27, 0));
        assert!(
            RelicData::load_from(crate::data::DIST_GAME, false)
                .collections()
                .next()
                .is_none()
        );
    }

    #[test]
    fn compound_chances() {
        let data = RelicData::load_from(crate::data::DIST_GAME, true);
        // 660,000,000 / 0.65 / 1e8 = 10.1538… → 10.1538 × 1e8.
        assert_eq!(data.compound_chance(1, RelicGrade::Common), 1_015_380_000);
        // Against a lower grade the up-grade modifier divides.
        assert_eq!(data.compound_chance(2, RelicGrade::Common), 678_860_000);
    }
}
