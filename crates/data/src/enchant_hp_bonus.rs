//! Port of `data/xml/EnchantItemHPBonusData` — `data/stats/enchantHPBonus.xml`,
//! the flat max-HP an **enchanted armour piece** grants on top of its own
//! stats.
//!
//! One list of twelve bonuses per crystal grade, indexed by enchant level: a
//! +4 B-grade breastplate is worth 21 HP, a +12 one 315. Nothing read this
//! file, so every enchanted armour set in the game was worth exactly its
//! unenchanted stats — which is the sort of gap a player notices as "my +10
//! set has less HP than it should" and a test suite never notices at all.

use crate::item_data::kinds::CrystalType;
use crate::xml;
use commons::unsigned::ToUnsigned;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

pub const ENCHANT_HP_BONUS_FILE: &str = "data/stats/enchantHPBonus.xml";

/// Java's `FULL_ARMOR_MODIFIER`, with its own `// TODO: Move it to config!`
/// still attached upstream: a one-piece suit is worth half again as much as the
/// same grade's chest piece.
const FULL_ARMOR_MODIFIER: f64 = 1.5;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantHpBonusData {
    by_grade: FxHashMap<CrystalType, Vec<i32>>,
}

impl EnchantHpBonusData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        let what = "EnchantHpBonusData";
        Self::parse_str(&xml::read_required(what, file_path, ENCHANT_HP_BONUS_FILE))
    }

    fn parse_str(content: &str) -> Self {
        let mut by_grade: FxHashMap<CrystalType, Vec<i32>> = FxHashMap::default();
        let mut current: Option<CrystalType> = None;
        let mut text = String::new();
        for event in xml::events(content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "enchantHP" => {
                    // The file declares `grade="S80"` **twice**. Java stores
                    // into an `EnumMap`, so the second row silently replaces the
                    // first; inserting into a map here does the same thing.
                    current = Some(xml::attr_parse::<CrystalType>(&e, "grade").unwrap_or_default());
                    if let Some(g) = current {
                        by_grade.insert(g, Vec::with_capacity(12));
                    }
                }
                Event::Start(e) if e.name().as_ref() == "bonus" => {
                    text.clear();
                    let _ = e;
                }
                Event::Text(t) => {
                    text = t.trim().to_string();
                }
                Event::End(e) if e.name().as_ref() == "bonus" => {
                    if let Some(g) = current
                        && let Ok(v) = text.parse::<i32>()
                        && let Some(list) = by_grade.get_mut(&g)
                    {
                        list.push(v);
                    }
                    text.clear();
                }
                Event::End(e) if e.name().as_ref() == "enchantHP" => current = None,
                _ => {}
            }
        }
        info!(
            "EnchantHpBonusData: Loaded {} enchant HP bonuses.",
            by_grade.len()
        );
        Self { by_grade }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Java `getHPBonus(item)`.
    ///
    /// `enchant <= 0` is worth nothing, and the level indexes the grade's list
    /// clamped to its length — so a +20 piece keeps the +12 figure rather than
    /// running off the end. `SLOT_FULL_ARMOR` takes the ×1.5.
    ///
    /// The grade is `getCrystalTypePlus()`, which folds S80/S84 into S — a
    /// no-op below S, i.e. everywhere on this chronicle.
    ///
    /// Java reads `getOlyEnchantLevel()` rather than the raw level, which caps
    /// the enchant during an Olympiad match at `OlympiadArmorEnchantLimit`. That
    /// key is **-1 on this dist** (no limit), so the two are the same number
    /// here and the caller needs no Olympiad context.
    #[must_use]
    pub fn bonus(&self, grade: CrystalType, enchant: i32, body_part: i64) -> f64 {
        if enchant <= 0 {
            return 0.0;
        }
        let Some(values) = self.by_grade.get(&grade.plus()) else {
            return 0.0;
        };
        if values.is_empty() {
            return 0.0;
        }
        let index = (enchant.min(values.len() as i32) - 1).to_usize();
        let bonus = f64::from(values[index]);
        if body_part == crate::item_data::SLOT_FULL_ARMOR {
            // Java truncates the product to `int`.
            (bonus * FULL_ARMOR_MODIFIER).trunc()
        } else {
            bonus
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::{SLOT_CHEST, SLOT_FULL_ARMOR};

    #[test]
    fn the_bonus_follows_the_grade_the_level_and_the_suit() {
        let d = EnchantHpBonusData::parse_str(
            r#"<list>
            <enchantHP grade="B"><bonus>5</bonus><bonus>11</bonus><bonus>21</bonus></enchantHP>
            <enchantHP grade="S"><bonus>1</bonus><bonus>2</bonus></enchantHP>
            <enchantHP grade="S"><bonus>8</bonus></enchantHP>
            </list>"#,
        );
        for (what, grade, enchant, body_part, want) in [
            ("no enchant", CrystalType::B, 0, SLOT_CHEST, 0.0),
            ("+1 is the first row", CrystalType::B, 1, SLOT_CHEST, 5.0),
            ("+3", CrystalType::B, 3, SLOT_CHEST, 21.0),
            ("past the last row", CrystalType::B, 30, SLOT_CHEST, 21.0),
            // 31.5, truncated as Java's `(int)` does.
            ("a one-piece suit", CrystalType::B, 3, SLOT_FULL_ARMOR, 31.0),
            // The second block replaces the first.
            ("a repeated grade", CrystalType::S, 2, SLOT_CHEST, 8.0),
            ("S80 reads the S rows", CrystalType::S80, 1, SLOT_CHEST, 8.0),
            ("a grade with no rows", CrystalType::D, 5, SLOT_CHEST, 0.0),
        ] {
            assert_eq!(d.bonus(grade, enchant, body_part), want, "{what}");
        }
    }
}
