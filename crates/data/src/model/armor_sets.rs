use crate::appearance_data::{AppearanceData, AppearanceType};
use crate::armor_set_data::{ArmorSetData, ArmorSetStats};
use crate::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use commons::number::ToNumber;

/// Only these five slots set the set's enchant floor; the shield never does.
const ARMOR_SET_SLOTS: [PaperdollSlot; 5] = [
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Head,
    PaperdollSlot::Gloves,
    PaperdollSlot::Feet,
];

fn pieces_count(inv: &Inventory, required: &[i32]) -> i32 {
    pieces_count_by(inv, required, |it| it.item_id)
}

fn pieces_count_by(inv: &Inventory, required: &[i32], id: impl Fn(&ItemInstance) -> i32) -> i32 {
    inv.equipped_items()
        .iter()
        .filter(|it| required.contains(&id(it)))
        .count()
        .to_i32()
}

/// The lowest enchant among the set pieces in the five armor slots; 0 unless
/// the set is complete.
fn lowest_set_enchant(inv: &Inventory, required: &[i32], minimum_pieces: i32) -> i32 {
    if pieces_count(inv, required) < minimum_pieces {
        return 0;
    }
    ARMOR_SET_SLOTS
        .iter()
        .filter_map(|&slot| inv.paperdoll_item(slot))
        .filter(|it| required.contains(&it.item_id))
        .map(|it| it.enchant_level)
        .min()
        .unwrap_or(0)
}

fn has_optional_equipped(
    inv: &Inventory,
    optional: &[i32],
    id: impl Fn(&ItemInstance) -> i32,
) -> bool {
    inv.equipped_items()
        .iter()
        .any(|it| optional.contains(&id(it)))
}

/// Where two sets grant the same skill, the higher level wins. A fixed
/// appearance look also counts sets by visual id, but the enchant floor is
/// always read by item id.
#[must_use]
pub fn granted_skills_for(
    data: &ArmorSetData,
    inv: &Inventory,
    appearance: &AppearanceData,
    race: i32,
) -> Vec<(i32, i32)> {
    let mut best: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let visual_id = |it: &ItemInstance| appearance.visual_id(&it.appearance, race);
    let mut seen_sets = std::collections::BTreeSet::new();
    let mut seen_visual_sets = std::collections::BTreeSet::new();
    for it in inv.equipped_items() {
        let by_id = data
            .sets_for_item(it.item_id)
            .iter()
            .filter_map(|&set_id| seen_sets.insert(set_id).then_some((set_id, false)));
        let by_id: Vec<(i32, bool)> = by_id.collect();
        let visual = visual_id(it);
        let fixed = visual > 0
            && appearance
                .stone(if it.appearance.stone_id > 0 {
                    it.appearance.stone_id
                } else {
                    visual
                })
                .is_some_and(|s| s.kind == AppearanceType::Fixed);
        let by_visual: Vec<(i32, bool)> = if fixed {
            data.sets_for_item(visual)
                .iter()
                .filter_map(|&set_id| seen_visual_sets.insert(set_id).then_some((set_id, true)))
                .collect()
        } else {
            Vec::new()
        };
        for (set_id, by_visual) in by_id.into_iter().chain(by_visual) {
            let Some(set) = data.get(set_id) else {
                continue;
            };
            let id = |it: &ItemInstance| if by_visual { visual_id(it) } else { it.item_id };
            let pieces = pieces_count_by(inv, &set.required_items, id);
            if pieces < set.minimum_pieces {
                continue;
            }
            let lowest = lowest_set_enchant(inv, &set.required_items, set.minimum_pieces);
            let has_optional = has_optional_equipped(inv, &set.optional_items, id);
            for skill in &set.skills {
                if skill.minimum_pieces > pieces
                    || skill.minimum_enchant > lowest
                    || (skill.optional && !has_optional)
                {
                    continue;
                }
                // Only passive set skills are handled: an active one would also
                // need an equip reuse delay and `SkillCoolTime`.
                let e = best.entry(skill.skill_id).or_insert(skill.level);
                *e = (*e).max(skill.level);
            }
        }
    }
    best.into_iter().collect()
}

#[must_use]
pub fn set_stat_sums_for(data: &ArmorSetData, inv: &Inventory) -> ArmorSetStats {
    let mut total = ArmorSetStats::default();
    let mut applied = std::collections::BTreeSet::new();
    for it in inv.equipped_items() {
        for &set_id in data.sets_for_item(it.item_id) {
            if !applied.insert(set_id) {
                continue;
            }
            let Some(set) = data.get(set_id) else {
                continue;
            };
            if set.stats == ArmorSetStats::default() {
                continue;
            }
            if pieces_count(inv, &set.required_items) >= set.minimum_pieces {
                total += set.stats;
            }
        }
    }
    total
}

#[must_use]
pub fn max_set_enchant_for(data: &ArmorSetData, inv: &Inventory) -> i32 {
    let mut best = 0;
    let mut seen = std::collections::BTreeSet::new();
    for it in inv.equipped_items() {
        for &set_id in data.sets_for_item(it.item_id) {
            if !seen.insert(set_id) {
                continue;
            }
            let Some(set) = data.get(set_id) else {
                continue;
            };
            best = best.max(lowest_set_enchant(
                inv,
                &set.required_items,
                set.minimum_pieces,
            ));
        }
    }
    best
}
