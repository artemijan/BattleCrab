//! Port of `VariationData` (`data/stats/augmentation/Variations.xml`) — the
//! **augmentation roll engine**. A life stone ("mineral") augments an item with
//! up to three rolled options; this resolves *which* option ids come out, plus
//! the gemstone/adena fees.
//!
//! Structure (Essence `VariationData.parseDocument`):
//! - `<variation mineralId itemGroup>` — a mineral may carry several
//!   variations, one per item group. Each holds up to three
//!   `<optionGroup order="0"|"1"|"2">`, each a list of `<optionCategory
//!   chance>` holding weighted `<option id chance>` / `<optionRange from to
//!   chance>` entries and, optionally, `<item id>` / `<items from to>` that
//!   restrict the category to those target items.
//! - `getVariation(mineral, item)` picks the variation whose item group holds
//!   the target item, else the mineral's first variation.
//! - The augment rolls one option per group (`generateRandomVariation`): a
//!   weighted pick of a category by its chance, then of an option within it
//!   (`OptionDataGroup.getRandomEffect` / `OptionDataCategory.getRandomOptions`).
//! - `<itemGroups>` + `<fees>` map (item id, mineral id) → the gemstone, adena
//!   and cancel fees.
//!
//! Every option id the shipped file names exists in `OptionData`, so Java's
//! missing-option skips (`return` out of the option or the rest of a range)
//! are not reproduced. The shipped file also has no `order="2"` group and no
//! item-restricted category, so the third option always rolls empty here.
//!
//! Scope: this is the pure data + roll core (the enchant-engine pattern). What
//! each rolled option *does* — the `stats/augmentation/options/*` effect set
//! (stat bonuses / granted skills) — and the refine Ex-packet client flow are
//! separate layers built on top of the option ids this produces.

use std::collections::{HashMap, HashSet};

use crate::data::xml;
use crate::data::xml::attr_str as attr;
use quick_xml::events::Event;
use tracing::info;

pub const VARIATIONS_FILE: &str = "data/stats/augmentation/Variations.xml";

/// One `<optionCategory>` — a weighted set of option ids (Java
/// `OptionDataCategory`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct OptionCategory {
    chance: f64,
    /// `(option_id, chance)`, one entry per id: Java's `Map.put` keeps a
    /// repeated id once, with the later chance.
    options: Vec<(i32, f64)>,
    /// `<item>` / `<items>`: the target items this category is limited to;
    /// empty means every item.
    item_ids: HashSet<i32>,
}

impl OptionCategory {
    fn put_option(&mut self, id: i32, chance: f64) {
        match self.options.iter_mut().find(|(o, _)| *o == id) {
            Some(entry) => entry.1 = chance,
            None => self.options.push((id, chance)),
        }
    }

    /// Java `getRandomOptions`: one cumulative pass, `None` when the roll
    /// falls past the last weight. `rng` yields `[0,1)`.
    fn random_option(&self, rng: &mut dyn FnMut() -> f64) -> Option<i32> {
        if self.options.is_empty() {
            return None;
        }
        let mut random = rng() * 100.0;
        for (id, chance) in &self.options {
            if *chance >= random {
                return Some(*id);
            }
            random -= chance;
        }
        None
    }
}

/// One `<optionGroup>` — a weighted list of categories (Java `OptionDataGroup`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct OptionGroup {
    categories: Vec<OptionCategory>,
}

impl OptionGroup {
    /// Java `getRandomEffect(itemId)`: re-roll until a category the item may
    /// use is hit, then return that category's pick (which may be `None`). An
    /// empty category hit means "roll nothing". Categories restricted to other
    /// items are skipped, and once every category is skipped the result is
    /// `None`.
    fn random_effect(&self, item_id: i32, rng: &mut dyn FnMut() -> f64) -> Option<i32> {
        let usable = |c: &OptionCategory| c.item_ids.is_empty() || c.item_ids.contains(&item_id);
        // Java loops forever when the usable categories weigh nothing; stop
        // instead.
        if !self.categories.iter().any(|c| usable(c) && c.chance > 0.0) {
            return None;
        }
        loop {
            let mut random = rng() * 100.0;
            for category in self.categories.iter().filter(|c| usable(c)) {
                if random < category.chance {
                    return category.random_option(rng);
                }
                random -= category.chance;
            }
        }
    }
}

/// One life-stone variation for one item group (Java `Variation`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Variation {
    pub mineral_id: i32,
    /// `itemGroup`, -1 when absent.
    pub item_group: i32,
    effects: [Option<OptionGroup>; 3],
}

/// The cost of augmenting (and cancelling) a given item with a given mineral
/// (Java `VariationFee`).
impl Variation {
    /// `VariationProbList`'s per-group map: every category's options, keyed
    /// by option id in id order, a later category's chance replacing an
    /// earlier one. Empty for a missing group.
    pub fn option_chances(&self, order: usize) -> Vec<(i32, f64)> {
        let mut map = std::collections::BTreeMap::new();
        if let Some(group) = self.effects.get(order).and_then(Option::as_ref) {
            for category in &group.categories {
                for &(id, chance) in &category.options {
                    map.insert(id, chance);
                }
            }
        }
        map.into_iter().collect()
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct VariationFee {
    /// The gemstone item id spent on the augment; 0 for none.
    pub item_id: i32,
    pub item_count: i64,
    /// The adena spent on the augment.
    pub adena_fee: i64,
    /// The adena cost to remove the augment.
    pub cancel_fee: i64,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct VariationData {
    /// mineral id → its variations, in document order.
    variations: HashMap<i32, Vec<Variation>>,
    /// item group id → item ids.
    item_groups: HashMap<i32, HashSet<i32>>,
    /// item id → (mineral id → fee).
    fees: HashMap<i32, HashMap<i32, VariationFee>>,
}

impl VariationData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{VARIATIONS_FILE}")) {
            data.parse(&content);
        }
        info!(
            "VariationData: Loaded {} item groups, {} variations, {} fee items.",
            data.item_groups.len(),
            data.variations.len(),
            data.fees.len()
        );
        data
    }

    pub fn empty() -> Self {
        Self::default()
    }

    /// Number of minerals with a variation (Java `getVariationCount`).
    pub fn variation_count(&self) -> usize {
        self.variations.len()
    }

    /// Java `hasVariation`: whether `mineral_id` is a known life stone.
    pub fn has_variation(&self, mineral_id: i32) -> bool {
        self.variations
            .get(&mineral_id)
            .is_some_and(|v| !v.is_empty())
    }

    /// Java `getVariation(mineralId, item)`: the variation whose item group
    /// holds `item_id`, else the mineral's first one.
    pub fn variation(&self, mineral_id: i32, item_id: i32) -> Option<&Variation> {
        let variations = self.variations.get(&mineral_id)?;
        variations
            .iter()
            .find(|v| {
                self.item_groups
                    .get(&v.item_group)
                    .is_some_and(|g| g.contains(&item_id))
            })
            .or_else(|| variations.first())
    }

    /// Java `generateRandomVariation(variation, targetItem)`: one roll per
    /// option group, in order. `rng` yields `[0,1)` (drive it with
    /// `World::roll_f64`); a missing group or an empty roll is `None`.
    pub fn generate(
        variation: &Variation,
        target_item_id: i32,
        rng: &mut dyn FnMut() -> f64,
    ) -> [Option<i32>; 3] {
        std::array::from_fn(|order| {
            variation.effects[order]
                .as_ref()
                .and_then(|g| g.random_effect(target_item_id, rng))
        })
    }

    /// Java `getFee(itemId, mineralId)`.
    pub fn fee(&self, item_id: i32, mineral_id: i32) -> Option<&VariationFee> {
        self.fees.get(&item_id)?.get(&mineral_id)
    }

    /// Java `hasFeeData`: whether `item_id` can be augmented at all, whichever
    /// mineral is used.
    pub fn has_fee_data(&self, item_id: i32) -> bool {
        self.fees.get(&item_id).is_some_and(|f| !f.is_empty())
    }

    /// Java `getCancelFee`: the adena cost to remove `item_id`'s augment. Falls
    /// back to any fee for the item when the exact mineral isn't listed;
    /// `None` (Java's -1) when the item has no fee data at all.
    pub fn cancel_fee(&self, item_id: i32, mineral_id: i32) -> Option<i64> {
        let fees = self.fees.get(&item_id)?;
        fees.get(&mineral_id)
            .or_else(|| fees.values().next())
            .map(|f| f.cancel_fee)
    }

    // ---- parsing -------------------------------------------------------

    fn parse(&mut self, content: &str) {
        // variation-building state
        let mut cur_variation: Option<Variation> = None;
        let mut cur_order = 0usize;
        let mut cur_group = OptionGroup::default();
        let mut cur_category = OptionCategory::default();
        let mut in_category = false;

        // itemGroups / fees state
        let mut cur_group_id: Option<i32> = None;
        let mut cur_items: HashSet<i32> = HashSet::new();
        let mut cur_fee: Option<(i32, VariationFee)> = None; // (itemGroup id, fee)
        let mut cur_fee_minerals: Vec<i32> = Vec::new();

        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "variation" => {
                        cur_variation =
                            attr(&e, "mineralId")
                                .and_then(parse_i32)
                                .map(|mineral_id| Variation {
                                    mineral_id,
                                    item_group: attr(&e, "itemGroup")
                                        .and_then(parse_i32)
                                        .unwrap_or(-1),
                                    effects: Default::default(),
                                });
                    }
                    "optionGroup" => {
                        cur_order = attr(&e, "order").and_then(parse_i32).unwrap_or(0) as usize;
                        cur_group = OptionGroup::default();
                    }
                    "optionCategory" => {
                        cur_category = OptionCategory {
                            chance: attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0),
                            ..Default::default()
                        };
                        in_category = true;
                    }
                    "option" => {
                        if let Some(id) = attr(&e, "id").and_then(parse_i32) {
                            let chance = attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0);
                            cur_category.put_option(id, chance);
                        }
                    }
                    "optionRange" => {
                        if let (Some(from), Some(to)) = (
                            attr(&e, "from").and_then(parse_i32),
                            attr(&e, "to").and_then(parse_i32),
                        ) {
                            let chance = attr(&e, "chance").and_then(parse_f64).unwrap_or(0.0);
                            for id in from..=to {
                                cur_category.put_option(id, chance);
                            }
                        }
                    }
                    "items" if in_category => {
                        if let (Some(from), Some(to)) = (
                            attr(&e, "from").and_then(parse_i32),
                            attr(&e, "to").and_then(parse_i32),
                        ) {
                            cur_category.item_ids.extend(from..=to);
                        }
                    }
                    "itemGroup" => {
                        cur_group_id = attr(&e, "id").and_then(parse_i32);
                        cur_items = HashSet::new();
                    }
                    "item" => {
                        if let Some(id) = attr(&e, "id").and_then(parse_i32) {
                            if in_category {
                                cur_category.item_ids.insert(id);
                            } else {
                                cur_items.insert(id);
                            }
                        }
                    }
                    "fee" => {
                        let group_id = attr(&e, "itemGroup").and_then(parse_i32).unwrap_or(0);
                        let long = |name: &str| attr(&e, name).and_then(parse_i64).unwrap_or(0);
                        let fee = VariationFee {
                            item_id: attr(&e, "itemId").and_then(parse_i32).unwrap_or(0),
                            item_count: long("itemCount"),
                            adena_fee: long("adenaFee"),
                            cancel_fee: long("cancelFee"),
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
                        in_category = false;
                        cur_group.categories.push(std::mem::take(&mut cur_category))
                    }
                    "optionGroup" => {
                        let group = std::mem::take(&mut cur_group);
                        if let Some(v) = cur_variation.as_mut()
                            && let Some(slot) = v.effects.get_mut(cur_order)
                        {
                            *slot = Some(group);
                        }
                    }
                    "variation" => {
                        if let Some(v) = cur_variation.take() {
                            self.variations.entry(v.mineral_id).or_default().push(v);
                        }
                    }
                    // A repeated group id merges into the earlier one.
                    "itemGroup" => {
                        if let Some(id) = cur_group_id.take() {
                            self.item_groups
                                .entry(id)
                                .or_default()
                                .extend(std::mem::take(&mut cur_items));
                        }
                    }
                    // `<fees>` follows `<itemGroups>`, so the group is known.
                    "fee" => {
                        if let Some((group_id, fee)) = cur_fee.take()
                            && let Some(items) = self.item_groups.get(&group_id)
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

fn parse_i64(s: String) -> Option<i64> {
    s.trim().parse().ok()
}

fn parse_f64(s: String) -> Option<f64> {
    s.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    #[test]
    fn loads_variations_and_fees() {
        let d = VariationData::load_from(DIST);
        assert_eq!(d.variation_count(), 37);
        assert!(d.has_variation(94185), "Dim Life Stone Lv. 1 - Weapon");
        assert!(!d.has_variation(1), "non-mineral absent");
        // Bastard Sword (69, item group 0) + Dim Life Stone Lv. 1: adena only.
        let fee = d.fee(69, 94185).expect("fee for Bastard Sword");
        assert_eq!(
            (fee.item_id, fee.item_count, fee.adena_fee, fee.cancel_fee),
            (0, 0, 300_000, 100_000)
        );
        assert_eq!(d.cancel_fee(69, 94185), Some(100_000));
        assert!(d.has_fee_data(69));
        assert!(!d.has_fee_data(57));
    }

    /// A mineral with one variation per item group picks the target's group,
    /// and falls back to its first variation for an item in none of them.
    #[test]
    fn the_variation_follows_the_item_group() {
        let d = VariationData::load_from(DIST);
        assert_eq!(d.variation(94187, 58).map(|v| v.item_group), Some(3));
        assert_eq!(d.variation(94187, 69).map(|v| v.item_group), Some(6));
        assert!(d.variation(1, 69).is_none());
    }

    #[test]
    fn generate_rolls_one_option_per_group() {
        let d = VariationData::load_from(DIST);
        // A deterministic low roll lands on each group's first option.
        let mut low = || 0.0_f64;
        let v = d.variation(94185, 69).expect("variation");
        assert_eq!(
            VariationData::generate(v, 69, &mut low),
            [Some(33929), Some(34089), None],
            "no order=2 group on this dist"
        );
        let v = d.variation(94187, 58).expect("variation");
        assert_eq!(VariationData::generate(v, 58, &mut low)[0], Some(34782));
    }
}
