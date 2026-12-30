//! Enchant options — `EnchantItemOptions.xml`, applied while the item is worn
//! (`Item.applyEnchantStats` / `clearEnchantStats`).

use super::*;
use data::item_data::kinds::ItemKind;
use data::item_data::template::ItemTemplate;
use data::model::stats::Stat;
use data::option_data::OptionEntry;
use std::collections::BTreeMap;

const SHIRT: i32 = 50001;
const PLAYER: i32 = 8920;

/// Options that add M. Def.: `(id, amount)`. The first two are the shirt's at
/// +0 and +1, the third is an augment's.
const M_DEF: [(i32, f64); 3] = [(101, 8.0), (102, 13.0), (103, 5.0)];
/// What the shirt shows at +7.
const AT_7: [i32; 3] = [111, 112, 113];

/// A shirt with an option at +0, another at +1, three at +7 and none elsewhere.
fn shirt_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    for (id, amount) in M_DEF {
        world.data.options.insert_for_test(OptionEntry {
            id,
            effects: vec![data::model::skill::effects::StatModifierEffect {
                stat: Stat::MagicalDefence,
                mode: data::model::stats::StatModifierType::Diff,
                amount,
                ..test_stat_modifier_effect()
            }],
            ..Default::default()
        });
    }
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: SHIRT,
        kind: ItemKind::Armor,
        type2: data::item_data::TYPE2_SHIELD_ARMOR,
        body_part: data::item_data::SLOT_UNDERWEAR,
        enchant_options: BTreeMap::from([(0, [101, 0, 0]), (1, [102, 0, 0]), (7, AT_7)]),
        ..ItemTemplate::for_test()
    });
    world.id_pool = 0x4a00_0000..0x4a00_0100;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

fn give_shirt(world: &mut World, enchant: i32) -> i32 {
    inventory::add_inventory_item(world, PLAYER, SHIRT, 1).unwrap();
    let oid = item_oid(world, PLAYER, SHIRT);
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
    let (mut world, _rx) = shirt_world();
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
    let (mut world, _rx) = shirt_world();
    let shirt = give_shirt(&mut world, 0);
    let base = mdef_add(&world);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);

    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 1);
    assert_eq!(mdef_add(&world) - base, 13.0, "+1's option, not both");

    // A level with no line carries nothing.
    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 15);
    assert_eq!(mdef_add(&world), base);
}

/// Destroying the worn item clears what it applied.
#[test]
fn destroying_the_worn_item_clears_its_options() {
    let (mut world, _rx) = shirt_world();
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
    let (mut world, _rx) = shirt_world();
    let shirt = give_shirt(&mut world, 7);
    let mut item = *world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .by_object_id(shirt)
        .unwrap();
    let template = world.data.item_data.get(SHIRT).unwrap();
    let mut w = commons::network::PacketWriter::new();
    network::enter_world::write_item_entry(&mut w, &item, template, false);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0], 0x04, "mask");
    let mut tail = Vec::new();
    for id in AT_7 {
        tail.extend_from_slice(&i32::to_le_bytes(id));
    }
    assert!(bytes.ends_with(&tail), "the three ids close the block");

    item.enchant_level = 11;
    let mut w = commons::network::PacketWriter::new();
    network::enter_world::write_item_entry(&mut w, &item, template, false);
    assert_eq!(w.into_bytes()[0], 0, "no line at +11");
}

/// A re-equip at a new enchant lists the item twice (off, then on); its
/// augment must still apply once.
#[test]
fn a_reequip_does_not_stack_the_augment() {
    let (mut world, _rx) = shirt_world();
    let shirt = give_shirt(&mut world, 20); // no enchant line at +20 or +21
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_augmentation(shirt, 0, 103, 0);
    let base = mdef_add(&world);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(mdef_add(&world) - base, 5.0);

    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 21);
    assert_eq!(mdef_add(&world) - base, 5.0);
}
