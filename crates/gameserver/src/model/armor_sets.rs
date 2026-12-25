//! What a worn armor set amounts to, read off the gear alone — Java's
//! `ArmorSet` piece/enchant counting and the two `PaperdollCache`
//! derivations that read sets (`getBaseStatValue`, `getMaxSetEnchant`), plus
//! the skills the worn sets grant.
//!
//! Pure functions of the inventory and the datapack, so the login path
//! (`Player::from_char`) and the packet builders can use them without a
//! world. Applying the result — the skill diff, the stat recompute, the
//! client refresh — is [`crate::game_loop::items::armor_sets`]'s.

use crate::data::appearance_data::{AppearanceData, AppearanceType};
use crate::data::armor_set_data::{ArmorSetData, ArmorSetStats};
use crate::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
use crate::world::World;

/// Java `ArmorSet.ARMORSET_SLOTS` — the five slots `getLowestSetEnchant` walks.
/// Deliberately *not* every paperdoll slot: the shield is an optional item and
/// never contributes to the set's enchant floor.
const ARMOR_SET_SLOTS: [PaperdollSlot; 5] = [
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Head,
    PaperdollSlot::Gloves,
    PaperdollSlot::Feet,
];

/// Java `ArmorSet.getPiecesCountById` — how many *equipped* items are required
/// pieces of this set.
///
/// Counts paperdoll slots, not inventory stacks, and a full-armor item occupies
/// only `Chest` (Java's `SLOT_FULL_ARMOR` case sets `Legs` to null), so a
/// one-piece body armor counts once rather than twice.
fn pieces_count(inv: &Inventory, required: &[i32]) -> i32 {
    pieces_count_by(inv, required, |it| it.item_id)
}

/// `ArmorSet.getPieceCount(player, idProvider)`: [`pieces_count`] matching each
/// worn item by `id` (its item id, or its visual id for a visual set).
fn pieces_count_by(inv: &Inventory, required: &[i32], id: impl Fn(&ItemInstance) -> i32) -> i32 {
    inv.equipped_items()
        .iter()
        .filter(|it| required.contains(&id(it)))
        .count() as i32
}

/// Java `ArmorSet.getLowestSetEnchant` — 0 unless the set is complete, else the
/// **lowest** enchant among the required pieces in the five armor slots.
///
/// Java seeds the search with `Byte.MAX_VALUE` and maps "nothing matched" back
/// to 0; a `min()` over the matching slots is the same thing without the
/// sentinel.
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

/// Java `ArmorSet.hasOptionalEquipped` — is one of the set's optional items
/// (the shield) worn?
fn has_optional_equipped(
    inv: &Inventory,
    optional: &[i32],
    id: impl Fn(&ItemInstance) -> i32,
) -> bool {
    inv.equipped_items()
        .iter()
        .any(|it| optional.contains(&id(it)))
}

/// The skills every worn set should be granting right now, as `(id, level)`.
///
/// Java's per-skill gates in `validateConditions`, in its order: enough pieces,
/// then the set's enchant floor, then the optional item. Where two sets grant
/// the same skill id, the higher level wins — Java reaches the same place by
/// skipping a grant when the player already has `>=` that level, and this way
/// the outcome doesn't depend on which set is visited first.
///
/// Java's listener runs twice per item: by item id, and — when the item's look
/// comes from a FIXED appearance stone — by visual id, with every worn item
/// then counted by its own visual id. The set's enchant floor is read by item
/// id in both (`getSetEnchant(player)`). A `visual="true"` set is otherwise an
/// ordinary set: Java never reads the flag, so wearing its real pieces counts.
pub(crate) fn granted_skills_for(
    data: &ArmorSetData,
    inv: &Inventory,
    appearance: &AppearanceData,
    race: i32,
) -> Vec<(i32, i32)> {
    let mut best: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let visual_id = |it: &ItemInstance| appearance.visual_id(&it.appearance, race);
    // Only sets some equipped item belongs to can qualify — Java's
    // `getSets(item.getId())` per paperdoll item. Visiting sets rather than
    // items keeps a set from being evaluated once per worn piece.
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
                // SKIP(census): Java's `applySkills` also arms an equip reuse
                // delay and re-sends `SkillCoolTime` for *active* set skills.
                // All 84 skills on the 37 sets a player can assemble on this
                // dist are `operateType="P"`, so no reachable set has an active
                // to arm. Re-census before adding one.
                let e = best.entry(skill.skill_id).or_insert(skill.level);
                *e = (*e).max(skill.level);
            }
        }
    }
    best.into_iter().collect()
}

/// The flat base-stat bonus of every *complete* worn set (Java
/// `PaperdollCache.getBaseStatValue`, which sums `getStatsBonus` over each
/// applied set exactly once — the `appliedSets` guard).
pub(crate) fn set_stat_sums(world: &World, oid: i32) -> ArmorSetStats {
    let Some(inv) = world.objects.get_component::<Inventory>(&oid) else {
        return ArmorSetStats::default();
    };
    set_stat_sums_for(&world.data.armor_sets, inv)
}

/// [`set_stat_sums`] against borrowed data — for the login path, where neither
/// the `Inventory` nor a `World` is available yet.
pub(crate) fn set_stat_sums_for(data: &ArmorSetData, inv: &Inventory) -> ArmorSetStats {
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
            if set.stats.is_zero() {
                continue;
            }
            if pieces_count(inv, &set.required_items) >= set.minimum_pieces {
                total += set.stats;
            }
        }
    }
    total
}

/// Java `Inventory.getArmorMinEnchant` → `PaperdollCache.getMaxSetEnchant`: the
/// **highest** `getLowestSetEnchant` across every worn set.
///
/// The naming is worth reading twice — "armor *min* enchant" is a max over
/// per-set minima, so a player wearing two sets gets the better one's floor.
/// This is the byte `UserInfo`/`CharInfo` carry, and it drives the +6 set glow.
pub(crate) fn max_set_enchant(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| max_set_enchant_for(&world.data.armor_sets, inv))
}

/// [`max_set_enchant`] against borrowed data (packet builders hold an
/// `Inventory` and a `GameData`, but no `World`).
pub(crate) fn max_set_enchant_for(data: &ArmorSetData, inv: &Inventory) -> i32 {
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
