//! Enchant options — Java `Item.applyEnchantStats` / `clearEnchantStats`. An
//! item listed in `EnchantItemOptions.xml` carries up to three options at
//! each enchant level, applied while it is worn, like an augment's.
//!
//! Java keeps the options it applied on the item (`_enchantOptions`) and
//! clears exactly those; here they are kept per item on the wearer, in
//! [`AppliedEnchantOptions`], so a destroyed or re-enchanted item still clears
//! what it gave.
//!
//! The calls follow Java's:
//! - the equip listener applies, after its expertise gate; the unequip
//!   listener clears, with none;
//! - an enchant change on a worn item clears the old level's and applies the
//!   new level's, with no grade check;
//! - enter-world applies every worn item's, with no grade check.
//!
//! Not reproduced: Java's option effects are a set of `BuffInfo`s, so an item
//! that both the login listener and `applyItemSkills` apply carries its
//! options twice until it comes off. Here, as for augments, an option applies
//! once.

use rustc_hash::FxHashMap;

use bevy_ecs::component::Component;

use crate::game_loop::world::World;
use data::model::inventory::Inventory;

/// The option ids each worn item applied, by item object id.
#[derive(Component, Debug, Clone, Default)]
pub struct AppliedEnchantOptions(pub FxHashMap<i32, Vec<i32>>);

/// Java `Item.applyEnchantStats`: a worn item's options at its enchant level.
pub(crate) fn apply(world: &mut World, player_oid: i32, item_oid: i32) {
    let Some((item_id, level)) = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .filter(|inv| inv.paperdoll_slot_of(item_oid).is_some())
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| (it.item_id, it.enchant_level))
    else {
        return;
    };
    let Some(ids) = world
        .data
        .item_data
        .get(item_id)
        .and_then(|t| t.enchant_options.get(&level).copied())
    else {
        return;
    };
    let mut applied = Vec::new();
    for id in ids {
        if world.data.options.get(id).is_some() {
            crate::game_loop::stats::options::apply_option_id(world, player_oid, id);
            applied.push(id);
        }
    }
    if applied.is_empty() {
        return;
    }
    if !world
        .objects
        .has_component::<AppliedEnchantOptions>(&player_oid)
    {
        world
            .objects
            .add_components(&player_oid, AppliedEnchantOptions::default());
    }
    if let Some(record) = world
        .objects
        .get_component_mut::<AppliedEnchantOptions>(&player_oid)
    {
        let entry = record.0.entry(item_oid).or_default();
        for id in applied {
            if !entry.contains(&id) {
                entry.push(id);
            }
        }
    }
}

/// Java `Item.clearEnchantStats`: remove what the item applied. Works for an
/// item that has already left the bag.
pub(crate) fn clear(world: &mut World, player_oid: i32, item_oid: i32) {
    let Some(ids) = world
        .objects
        .get_component_mut::<AppliedEnchantOptions>(&player_oid)
        .and_then(|record| record.0.remove(&item_oid))
    else {
        return;
    };
    crate::game_loop::stats::options::remove_option_ids(world, player_oid, &ids);
}

/// `setEnchantLevel`'s pair for a worn item, called with the item already at
/// its new level.
pub(crate) fn on_enchant_change(world: &mut World, player_oid: i32, item_oid: i32) {
    clear(world, player_oid, item_oid);
    apply(world, player_oid, item_oid);
}

/// `applyItemSkills`' `applyEnchantStats` for every worn item at enter-world.
pub(crate) fn apply_equipped(world: &mut World, player_oid: i32) {
    let worn = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();
    for item_oid in worn {
        apply(world, player_oid, item_oid);
    }
}
