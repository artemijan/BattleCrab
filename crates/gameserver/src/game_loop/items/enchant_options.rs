//! Applied options are remembered per item on the wearer, so a destroyed or
//! re-enchanted item still clears what it gave. Only the equip path checks
//! expertise; enchant changes and enter-world do not.

use crate::game_loop::character::inventory;
use rustc_hash::FxHashMap;

use bevy_ecs::component::Component;

use crate::game_loop::world::World;

#[derive(Component, Debug, Clone, Default)]
pub struct AppliedEnchantOptions(pub FxHashMap<i32, Vec<i32>>);

pub(crate) fn apply(world: &mut World, player_oid: i32, item_oid: i32) {
    let Some((item_id, level)) =
        inventory::worn_item(world, player_oid, item_oid).map(|it| (it.item_id, it.enchant_level))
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

/// Also works for an item that has already left the bag.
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

/// Call with the item already at its new level.
pub(crate) fn on_enchant_change(world: &mut World, player_oid: i32, item_oid: i32) {
    clear(world, player_oid, item_oid);
    apply(world, player_oid, item_oid);
}

pub(crate) fn apply_equipped(world: &mut World, player_oid: i32) {
    inventory::for_each_equipped(world, player_oid, apply);
}
