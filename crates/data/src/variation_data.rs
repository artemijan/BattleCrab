//! Port of `VariationData` (`data/stats/augmentation/Variations.xml`) — the
//! **augmentation roll engine**. A life stone ("mineral") augments a weapon
//! with two rolled options; this resolves *which* two option ids come out, plus
//! the gemstone/adena fees.
//!
//! Structure (per Java `VariationData.parseDocument`):
//! - `<variation mineralId=…>` → per-weapon-type (`warrior`/`mage`) pair of
//!   `<optionGroup order="0"|"1">`. Each group is a list of `<optionCategory
//!   chance=…>`, each holding weighted `<option id chance>` / `<optionRange
//!   from-to chance>` entries.
//! - The augment rolls one option from the `order=0` group and one from
//!   `order=1` (Java `generateRandomVariation`): a weighted pick of a category
//!   by its chance, then a weighted pick of an option within it (`OptionDataGroup`
//!   / `OptionDataCategory.getRandom*`).
//! - `<itemGroups>` + `<fees>` map (weapon item id, mineral id) → the make
//!   gemstone cost and the cancel fee.
//!
//! Scope: this is the pure data + roll core (the enchant-engine pattern). What
//! each rolled option *does* — the 390k-line `stats/augmentation/options/*`
//! effect set (stat bonuses / granted skills) — and the refine Ex-packet client
//! flow are separate layers built on top of the option ids this produces.

use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::attr_str as attr;
use quick_xml::events::Event;
use tracing::info;

pub const VARIATIONS_FILE: &str = "data/stats/augmentation/Variations.xml";

/// The two augment weapon-type routes (Java `VariationWeaponType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeaponKind {
    Warrior,
    Mage,
}

/// One `<optionCategory>` — a weighted set of option ids (Java
/// `OptionDataCategory`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct OptionCategory {
    chance: f64,
    /// `(option_id, chance)` in document order.
    options: Vec<(i32, f64)>,
}

impl OptionCategory {
    /// Weighted pick of one option id (Java `getRandomOptions`). `rng` yields
    /// `[0,1)`; the iteration-cap replaces Java's `do/while(result==null)`.
    fn random_option(&self, rng: &mut dyn FnMut() -> f64) -> Option<i32> {
        if self.options.is_empty() {
            return None;
        }
        for _ in 0..64 {
            let mut random = rng() * 100.0;
            for (id, chance) in &self.options {
                if *chance >= random {
                    return Some(*id);
                }
                random -= chance;
            }
        }
        // Degenerate weights (sum < 100): fall back to the last entry.
        self.options.last().map(|(id, _)| *id)
    }
}

/// Java's `options.put(opt, chance)` into a map: the same option twice in a
/// category is one entry, with the later chance (kept at its first place).
fn merge_repeated_options(category: &mut OptionCategory) {
    let mut at: FxHashMap<i32, usize> =
        FxHashMap::with_capacity_and_hasher(category.options.len(), rustc_hash::FxBuildHasher);
    let mut merged: Vec<(i32, f64)> = Vec::with_capacity(category.options.len());
    for &(id, chance) in &category.options {
        if let Some(&i) = at.get(&id) {
            merged[i].1 = chance;
        } else {
            at.insert(id, merged.len());
            merged.push((id, chance));
        }
    }
    category.options = merged;
}

/// One `<optionGroup>` — a weighted list of categories (Java `OptionDataGroup`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct OptionGroup {
    categories: Vec<OptionCategory>,
}

impl OptionGroup {
    /// Weighted pick of a category, then an option within it (Java
    /// `getRandomEffect`).
    fn random_effect(&self, rng: &mut dyn FnMut() -> f64) -> Option<i32> {
        if self.categories.is_empty() {
            return None;
        }
        for _ in 0..64 {
            let mut random = rng() * 100.0;
            for cat in &self.categories {
                if cat.chance >= random {
                    if let Some(id) = cat.random_option(rng) {
                        return Some(id);
                    }
                    break;
                }
                random -= cat.chance;
            }
        }
        self.categories.last().and_then(|c| c.random_option(rng))
    }
}

/// A life stone's variation (Java `Variation`): the two ordered option groups
/// for each weapon type.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Variation {
    warrior: [Option<OptionGroup>; 2],
    mage: [Option<OptionGroup>; 2],
}

impl Variation {
    fn groups(&self, kind: WeaponKind) -> &[Option<OptionGroup>; 2] {
        match kind {
            WeaponKind::Warrior => &self.warrior,
            WeaponKind::Mage => &self.mage,
        }
    }
}

/// The gemstone/adena cost of augmenting (and cancelling) with a given mineral
/// on a given weapon (Java `VariationFee`).
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct VariationFee {
    /// The gemstone item id spent on the augment.
    pub item_id: i32,
    pub item_count: i64,
    /// The adena cost to remove the augment.
    pub cancel_fee: i64,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct VariationData {
    variations: FxHashMap<i32, Variation>,
    /// weapon item id → (mineral id → fee).
    fees: FxHashMap<i32, FxHashMap<i32, VariationFee>>,
}

impl VariationData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    /// [`Self::load_from`], then Java's `OptionData.getOptions(id) == null`
    /// skip: an option id `OptionData` does not know is left out of its
    /// category (Java logs "Null option for id … mineral …").
    #[must_use]
    pub fn load_checked(file_path: &str, options: &crate::OptionData) -> Self {
        let mut data = Self::load_from(file_path);
        for (&mineral, variation) in &mut data.variations {
            for group in variation
                .warrior
                .iter_mut()
                .chain(variation.mage.iter_mut())
                .flatten()
            {
                for category in &mut group.categories {
                    category.options.retain(|&(id, _)| {
                        let known = options.get(id).is_some();
                        if !known {
                            tracing::warn!(
                                "VariationData: Null option for id {id} mineral {mineral}"
                            );
                        }
                        known
                    });
                }
            }
        }
        data
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{VARIATIONS_FILE}")) {
            data.parse(&content);
        }
        info!(
            "VariationData: Loaded {} variations, {} fee items.",
            data.variations.len(),
            data.fees.len()
        );
        data
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Number of loaded life-stone variations (Java `getVariationCount`).
    #[must_use]
    pub fn variation_count(&self) -> usize {
        self.variations.len()
    }

    /// Whether `mineral_id` is a known life stone.
    #[must_use]
    pub fn has_variation(&self, mineral_id: i32) -> bool {
        self.variations.contains_key(&mineral_id)
    }

    /// Roll the two augment options for `mineral_id` on a weapon of the given
    /// magic-ness (Java `generateRandomVariation`): option from the `order=0`
    /// group and from the `order=1` group. `rng` yields `[0,1)` (drive it with
    /// `World::roll_f64`). `None` if the mineral is unknown or a group is
    /// missing.
    pub fn generate(
        &self,
        mineral_id: i32,
        is_magic_weapon: bool,
        rng: &mut dyn FnMut() -> f64,
    ) -> Option<(i32, i32)> {
        let variation = self.variations.get(&mineral_id)?;
        let kind = if is_magic_weapon {
            WeaponKind::Mage
        } else {
            WeaponKind::Warrior
        };
        let groups = variation.groups(kind);
        let o1 = groups[0].as_ref()?.random_effect(rng)?;
        let o2 = groups[1].as_ref()?.random_effect(rng)?;
        Some((o1, o2))
    }

    /// The make/cancel fee for augmenting `item_id` with `mineral_id`.
    #[must_use]
    pub fn fee(&self, item_id: i32, mineral_id: i32) -> Option<&VariationFee> {
        self.fees.get(&item_id)?.get(&mineral_id)
    }

    /// Java `hasFeeData`: whether `item_id` can be augmented at all, whichever
    /// mineral is used.
    #[must_use]
    pub fn has_fee_data(&self, item_id: i32) -> bool {
        self.fees.contains_key(&item_id)
    }

    /// Java `getCancelFee`: the adena cost to remove `item_id`'s augment. Falls
    /// back to any fee for the item when the exact mineral isn't listed;
    /// `None` when the item has no fee data at all.
    #[must_use]
    pub fn cancel_fee(&self, item_id: i32, mineral_id: i32) -> Option<i64> {
        let fees = self.fees.get(&item_id)?;
        fees.get(&mineral_id)
            .or_else(|| fees.values().next())
            .map(|f| f.cancel_fee)
    }

    // ---- parsing -------------------------------------------------------

    fn parse(&mut self, content: &str) {
        // variation-building state
        let mut cur_variation = Variation::default();
        let mut cur_mineral: Option<i32> = None;
        let mut cur_kind = WeaponKind::Warrior;
        let mut cur_order = 0usize;
        let mut cur_group = OptionGroup::default();
        let mut cur_category = OptionCategory::default();

        // itemGroups / fees state
        let mut item_groups: FxHashMap<i32, Vec<i32>> = FxHashMap::default();
        let mut cur_group_id: Option<i32> = None;
        let mut cur_items: Vec<i32> = Vec::new();
        let mut cur_fee: Option<(i32, VariationFee)> = None; // (itemGroup id, fee)
        let mut cur_fee_minerals: Vec<i32> = Vec::new();

        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "variation" => cur_mineral = attr(&e, "mineralId").and_then(parse_i32),
                    "optionGroup" => {
                        cur_kind = match attr(&e, "weaponType").as_deref() {
                            Some("mage") => WeaponKind::Mage,
                            _ => WeaponKind::Warrior,
                        };
                        cur_order = attr(&e, "order").and_then(parse_i32).unwrap_or(0) as usize;
                        cur_group = OptionGroup::default();
                    }
                    "optionCategory" => {
                        cur_category = OptionCategory {
                            chance: attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0),
                            options: Vec::new(),
                        };
                    }
                    "option" => {
                        if let (Some(id), chance) = (
                            attr(&e, "id").and_then(parse_i32),
                            attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0),
                        ) {
                            cur_category.options.push((id, chance));
                        }
                    }
                    "optionRange" => {
                        if let (Some(from), Some(to), chance) = (
                            attr(&e, "from").and_then(parse_i32),
                            attr(&e, "to").and_then(parse_i32),
                            attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0),
                        ) {
                            for id in from..=to {
                                cur_category.options.push((id, chance));
                            }
                        }
                    }
                    "itemGroup" => {
                        cur_group_id = attr(&e, "id").and_then(parse_i32);
                        cur_items = Vec::new();
                    }
                    "item" => {
                        if let Some(id) = attr(&e, "id").and_then(parse_i32) {
                            cur_items.push(id);
                        }
                    }
                    "fee" => {
                        let group_id = attr(&e, "itemGroup").and_then(parse_i32).unwrap_or(0);
                        let fee = VariationFee {
                            item_id: attr(&e, "itemId").and_then(parse_i32).unwrap_or(0),
                            item_count: i64::from(
                                attr(&e, "itemCount").and_then(parse_i32).unwrap_or(0),
                            ),
                            cancel_fee: i64::from(
                                attr(&e, "cancelFee").and_then(parse_i32).unwrap_or(0),
                            ),
                        };
                        cur_fee = Some((group_id, fee));
                        cur_fee_minerals = Vec::new();
                    }
                    "mineral" => {
                        if let Some(id) = attr(&e, "id").and_then(parse_i32) {
                            cur_fee_minerals.push(id);
                        }
                    }
                    "mineralRange" => {
                        if let (Some(from), Some(to)) = (
                            attr(&e, "from").and_then(parse_i32),
                            attr(&e, "to").and_then(parse_i32),
                        ) {
                            cur_fee_minerals.extend(from..=to);
                        }
                    }
                    _ => {}
                },
                Event::End(e) => match e.name().as_ref() {
                    "optionCategory" => {
                        merge_repeated_options(&mut cur_category);
                        cur_group.categories.push(std::mem::take(&mut cur_category));
                    }
                    "optionGroup" => {
                        let slot = cur_order.min(1);
                        let group = std::mem::take(&mut cur_group);
                        match cur_kind {
                            WeaponKind::Warrior => cur_variation.warrior[slot] = Some(group),
                            WeaponKind::Mage => cur_variation.mage[slot] = Some(group),
                        }
                    }
                    "variation" => {
                        if let Some(mineral) = cur_mineral.take() {
                            self.variations
                                .insert(mineral, std::mem::take(&mut cur_variation));
                        }
                    }
                    "itemGroup" => {
                        if let Some(id) = cur_group_id.take() {
                            item_groups.insert(id, std::mem::take(&mut cur_items));
                        }
                    }
                    "fee" => {
                        if let Some((group_id, fee)) = cur_fee.take()
                            && let Some(items) = item_groups.get(&group_id)
                        {
                            for &item in items {
                                let entry = self.fees.entry(item).or_default();
                                for &mineral in &cur_fee_minerals {
                                    entry.insert(mineral, fee);
                                }
                            }
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn parse_i32(s: String) -> Option<i32> {
    s.trim().parse().ok()
}

fn parse_f64(s: String) -> Option<f64> {
    s.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Life stone 100 for both weapon types, 101 with one warrior group only,
    /// and the fee of weapons 500 and 501.
    fn variations() -> VariationData {
        let mut data = VariationData::empty();
        data.parse(
            r#"<list>
                <variations>
                    <variation mineralId="100">
                        <optionGroup weaponType="warrior" order="0">
                            <optionCategory chance="30"><option id="1" chance="100" /></optionCategory>
                            <optionCategory chance="70">
                                <optionRange from="10" to="12" chance="25" />
                                <option id="12" chance="50" />
                            </optionCategory>
                        </optionGroup>
                        <optionGroup weaponType="warrior" order="1">
                            <optionCategory chance="100"><option id="20" chance="100" /></optionCategory>
                        </optionGroup>
                        <optionGroup weaponType="mage" order="0">
                            <optionCategory chance="100"><option id="30" chance="100" /></optionCategory>
                        </optionGroup>
                        <optionGroup weaponType="mage" order="1">
                            <optionCategory chance="100"><option id="40" chance="100" /></optionCategory>
                        </optionGroup>
                    </variation>
                    <variation mineralId="101">
                        <optionGroup weaponType="warrior" order="0">
                            <optionCategory chance="100"><option id="50" chance="100" /></optionCategory>
                        </optionGroup>
                    </variation>
                </variations>
                <itemGroups>
                    <itemGroup id="1"><item id="500" /><item id="501" /></itemGroup>
                </itemGroups>
                <fees>
                    <fee itemGroup="1" itemId="2130" itemCount="4" cancelFee="9000">
                        <mineral id="100" />
                        <mineralRange from="200" to="202" />
                    </fee>
                    <fee itemGroup="2" itemId="2130" itemCount="1" cancelFee="1">
                        <mineral id="300" />
                    </fee>
                </fees>
            </list>"#,
        );
        data
    }

    /// Draws `values` in turn.
    fn rolls(values: &[f64]) -> impl FnMut() -> f64 + '_ {
        let mut values = values.iter().copied();
        move || values.next().expect("a roll too many")
    }

    /// Each group rolls a category, then an option in it, both by walking the
    /// chances; the weapon type picks the pair of groups.
    #[test]
    fn generate_produces_two_options_from_the_right_groups() {
        let d = variations();
        let warrior =
            |category, option| d.generate(100, false, &mut rolls(&[category, option, 0.0, 0.0]));
        assert_eq!(warrior(0.25, 0.0), Some((1, 20)), "25 <= 30");
        assert_eq!(warrior(0.5, 0.0), Some((10, 20)), "past the first category");
        assert_eq!(warrior(0.5, 0.4), Some((11, 20)), "40 - 25 <= 25");
        assert_eq!(warrior(0.5, 0.9), Some((12, 20)), "90 - 25 - 25 <= 50");
        assert_eq!(d.generate(100, true, &mut rolls(&[0.0; 4])), Some((30, 40)));

        assert!(!d.has_variation(1));
        assert_eq!(d.generate(1, false, &mut rolls(&[0.0; 4])), None, "unknown");
        assert!(d.has_variation(101));
        assert_eq!(
            d.generate(101, false, &mut rolls(&[0.0; 4])),
            None,
            "no order 1"
        );
        assert_eq!(
            d.generate(101, true, &mut rolls(&[0.0; 4])),
            None,
            "no mage groups"
        );
    }

    /// Java `put`s a category's options by id: 12 is in the range and on its
    /// own, and keeps one entry with the later chance.
    #[test]
    fn a_repeated_option_keeps_its_later_chance() {
        let d = variations();
        let group = d.variations[&100].warrior[0].as_ref().expect("order 0");
        assert_eq!(
            group.categories[1].options,
            [(10, 25.0), (11, 25.0), (12, 50.0)]
        );
    }

    /// A fee covers every weapon of its item group with every mineral it
    /// lists; one for an unknown group covers nothing.
    #[test]
    fn a_fee_covers_its_item_group_and_minerals() {
        let d = variations();
        for item in [500, 501] {
            for mineral in [100, 200, 201, 202] {
                let fee = d.fee(item, mineral).expect("covered");
                assert_eq!(
                    (fee.item_id, fee.item_count, fee.cancel_fee),
                    (2130, 4, 9000)
                );
            }
            assert!(d.fee(item, 203).is_none());
            assert!(d.fee(item, 300).is_none(), "the unknown group's");
        }
        assert!(d.has_fee_data(500) && !d.has_fee_data(502));
        assert_eq!(d.cancel_fee(500, 100), Some(9000));
        assert_eq!(d.cancel_fee(500, 999), Some(9000), "any of the item's fees");
        assert_eq!(d.cancel_fee(502, 100), None);
    }
}
