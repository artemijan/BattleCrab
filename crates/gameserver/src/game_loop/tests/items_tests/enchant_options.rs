//! Enchant options — `EnchantItemOptions.xml`, applied while the item is worn
//! (`Item.applyEnchantStats` / `clearEnchantStats`).

use super::*;
use crate::model::stats::Stat;

const POWER_SHIRT: i32 = 23085; // +0: option 24965 (M. Def. +8); +1: 24966 (+9)
const PLAYER: i32 = 8920;

fn world_with_dist() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.data.options =
        crate::data::option_data::OptionData::load_from(crate::data::DIST_GAME).into();
    crate::data::enchant_item_options::attach(
        crate::data::DIST_GAME,
        &mut world.data.item_data,
        &world.data.options,
    );
    world.id_pool = 0x4a00_0000..0x4a00_0100;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

fn give_shirt(world: &mut World, enchant: i32) -> i32 {
    inventory::add_inventory_item(world, PLAYER, POWER_SHIRT, 1).unwrap();
    let oid = world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == POWER_SHIRT)
        .unwrap()
        .object_id;
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_item_enchant(oid, enchant);
    oid
}

fn mdef_add(world: &World) -> f64 {
    crate::game_loop::helpers::stat_add(world, PLAYER, Stat::MagicalDefence)
}

/// Worn, the shirt carries its level's option; taken off, it is gone.
#[test]
fn a_worn_item_carries_its_levels_options() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give_shirt(&mut world, 0);
    let base = mdef_add(&world);

    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(mdef_add(&world) - base, 8.0);

    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(mdef_add(&world), base);
}

/// Changing a worn item's enchant swaps the old level's options for the new
/// level's.
#[test]
fn an_enchant_change_swaps_the_options() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give_shirt(&mut world, 0);
    let base = mdef_add(&world);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);

    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 1);
    assert_eq!(mdef_add(&world) - base, 9.0, "+1's option, not both");

    // A level with no line carries nothing.
    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 15);
    assert_eq!(mdef_add(&world), base);
}

/// Destroying the worn item clears what it applied.
#[test]
fn destroying_the_worn_item_clears_its_options() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give_shirt(&mut world, 0);
    let base = mdef_add(&world);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);

    items::destroy_item_by_object_id(&mut world, PLAYER, shirt, 1);
    assert_eq!(mdef_add(&world), base);
}

/// The item block sets `ENCHANT_EFFECT` (0x04) and writes the three ids, at
/// any enchant level that has a line — worn or not.
#[test]
fn the_item_block_shows_the_levels_options() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give_shirt(&mut world, 7);
    let mut item = *world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .by_object_id(shirt)
        .unwrap();
    let template = world.data.item_data.get(POWER_SHIRT).unwrap();
    let mut w = commons::network::PacketWriter::new();
    crate::network::enter_world::write_item_entry(&mut w, &item, template, false);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0], 0x04, "mask");
    let mut tail = Vec::new();
    for id in [24972, 24978, 24982] {
        tail.extend_from_slice(&i32::to_le_bytes(id));
    }
    assert!(bytes.ends_with(&tail), "the three ids close the block");

    item.enchant_level = 11;
    let mut w = commons::network::PacketWriter::new();
    crate::network::enter_world::write_item_entry(&mut w, &item, template, false);
    assert_eq!(w.into_bytes()[0], 0, "no line at +11");
}

/// A re-equip at a new enchant lists the item twice (off, then on); its
/// augment must still apply once.
#[test]
fn a_reequip_does_not_stack_the_augment() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give_shirt(&mut world, 20); // no enchant line at +20 or +21
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_augmentation(shirt, 0, 24965, 0);
    let base = mdef_add(&world);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(mdef_add(&world) - base, 8.0);

    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 21);
    assert_eq!(mdef_add(&world) - base, 8.0);
}
