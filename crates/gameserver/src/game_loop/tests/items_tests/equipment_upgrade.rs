//! The upgrade windows (`RequestUpgradeSystemResult`,
//! `ExUpgradeSystemNormalRequest`).

use super::worn_skills::gear;
use super::*;
use crate::data::equipment_upgrade_data::EquipmentUpgrade;
use crate::data::equipment_upgrade_normal_data::{EquipmentUpgradeNormal, UpgradeItem};
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{ADENA_ID, SLOT_CHEST, SLOT_NECK, SLOT_R_HAND};
use crate::model::inventory::Inventory;
use crate::model::stats::Element;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const P: i32 = 8990;
/// `ItemList`'s opcode.
const ITEM_LIST: u8 = 0x11;
const NECKLACE: i32 = 91244;
const NECKLACE_2: i32 = 91245;
const MATERIAL: i32 = 1459;
const SWORD: i32 = 93100;
const SWORD_2: i32 = 93101;
const ARMOR: i32 = 93102;
const ARMOR_2: i32 = 93103;
const SCROLL: i32 = 94383;
const BLESSING: i32 = 94208;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x4B00_0000..0x4B00_0200;
    let items = &mut world.data.item_data;
    for id in [ADENA_ID, MATERIAL, SCROLL, BLESSING] {
        items.insert_for_test(ItemTemplate {
            is_stackable: true,
            ..gear(id, ItemKind::Etc, 0)
        });
    }
    for id in [NECKLACE, NECKLACE_2] {
        items.insert_for_test(gear(id, ItemKind::Armor, SLOT_NECK));
    }
    for id in [SWORD, SWORD_2] {
        items.insert_for_test(gear(id, ItemKind::Weapon, SLOT_R_HAND));
    }
    for id in [ARMOR, ARMOR_2] {
        items.insert_for_test(gear(id, ItemKind::Armor, SLOT_CHEST));
    }
    let recipe = |id, from, enchant, to, result_enchant| EquipmentUpgrade {
        id,
        required_item_id: from,
        required_item_enchant: enchant,
        materials: vec![(MATERIAL, 200)],
        adena: 2_000_000,
        result_item_id: to,
        result_item_enchant: result_enchant,
        announce: false,
    };
    let upgrades = &mut world.data.equipment_upgrade.upgrades;
    upgrades.insert(1, recipe(1, NECKLACE, 5, NECKLACE_2, 0));
    upgrades.insert(2, recipe(2, SWORD, 0, SWORD_2, 3));
    upgrades.insert(3, recipe(3, ARMOR, 0, ARMOR_2, 0));
    let mut rx = ingame_player(&mut world, 1, P, 0, 0, 0);
    inventory::add_inventory_item(&mut world, P, ADENA_ID, 5_000_000);
    inventory::add_inventory_item(&mut world, P, MATERIAL, 500);
    drain(&mut rx);
    (world, rx)
}

fn give(world: &mut World, id: i32, enchant: i32) -> i32 {
    let oid = inventory::add_inventory_item(world, P, id, 1).unwrap()[0];
    inv(world).set_enchant_level(oid, enchant);
    oid
}

fn inv(world: &mut World) -> &mut Inventory {
    world.objects.get_component_mut::<Inventory>(&P).unwrap()
}

fn find(world: &World, id: i32) -> Option<crate::model::inventory::ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&P)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == id)
        .copied()
}

fn upgrade(world: &mut World, oid: i32, upgrade_id: i32) {
    let body: Vec<u8> = [oid, upgrade_id]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    on_packet(world, 1, ex_packet(exop::EX_UPGRADE_SYSTEM_REQUEST, &body));
}

/// `ExUpgradeSystemResult`'s (success, object id).
fn result(pkt: &[u8]) -> (i16, i32) {
    (
        i16::from_le_bytes([pkt[3], pkt[4]]),
        i32::from_le_bytes(pkt[5..9].try_into().unwrap()),
    )
}

/// **An upgrade takes the item, the materials and the adena, and gives the
/// result with the old augmentation, soul crystal options (moved up to the
/// first slot) and look; the answer comes after the item list, half a
/// second later.**
#[test]
fn an_upgrade_carries_the_item_over() {
    let (mut world, mut rx) = world();
    let oid = give(&mut world, NECKLACE, 5);
    inv(&mut world).set_augmentation(oid, 36700, [1, 2, 3]);
    inv(&mut world).set_ensoul_options(oid, [0, 77], 88);
    inv(&mut world).set_visual(oid, 94026, 0);
    upgrade(&mut world, oid, 1);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| p[0] == ITEM_LIST));
    assert!(
        !out.iter()
            .any(|p| is_ex(p, opcodes::EX_UPGRADE_SYSTEM_RESULT))
    );
    assert!(find(&world, NECKLACE).is_none());
    assert_eq!(inventory::count_of(&world, P, MATERIAL), 300);
    assert_eq!(inventory::adena(&world, P), 3_000_000);
    let new = find(&world, NECKLACE_2).unwrap();
    assert_eq!((new.augment_mineral, new.augment_option3), (36700, 3));
    assert_eq!(
        (new.ensoul_options, new.ensoul_special_option),
        ([77, 0], 88)
    );
    assert_eq!(new.visual_id, 94026);

    advance_ticks(&mut world, 5);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UPGRADE_SYSTEM_RESULT).unwrap();
    assert_eq!(result(&pkt), (1, new.object_id));
}

/// **A weapon takes the old attack attribute and the result's enchant; an
/// armor takes the old defences.**
#[test]
fn an_upgrade_carries_the_attributes() {
    let (mut world, mut rx) = world();
    let sword = give(&mut world, SWORD, 0);
    inv(&mut world)
        .elementals_mut(sword)
        .unwrap()
        .set(Element::Fire, 150);
    upgrade(&mut world, sword, 2);
    let new = find(&world, SWORD_2).unwrap();
    assert_eq!(new.elementals.get(Element::Fire), Some(150));
    assert_eq!(new.enchant_level, 3);

    let armor = give(&mut world, ARMOR, 0);
    {
        let e = inv(&mut world).elementals_mut(armor).unwrap();
        e.set(Element::Water, 30);
        e.set(Element::Dark, 12);
    }
    upgrade(&mut world, armor, 3);
    let new = find(&world, ARMOR_2).unwrap();
    assert_eq!(new.elementals.get(Element::Water), Some(30));
    assert_eq!(new.elementals.get(Element::Dark), Some(12));
    drain(&mut rx);
}

/// **A wrong enchant, a short material, a missing item or recipe all
/// answer (0, 0) and take nothing.**
#[test]
fn a_refused_upgrade_takes_nothing() {
    let (mut world, mut rx) = world();
    let oid = give(&mut world, NECKLACE, 4);
    upgrade(&mut world, oid, 1);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UPGRADE_SYSTEM_RESULT).unwrap();
    assert_eq!(result(&pkt), (0, 0));
    assert!(find(&world, NECKLACE).is_some());

    inv(&mut world).set_enchant_level(oid, 5);
    inventory::destroy_item_by_item_id(&mut world, 1, P, MATERIAL, 301, false);
    drain(&mut rx);
    upgrade(&mut world, oid, 1);
    assert_eq!(
        result(&find_ex_opcode(&mut rx, opcodes::EX_UPGRADE_SYSTEM_RESULT).unwrap()),
        (0, 0)
    );
    for (oid, id) in [(oid, 99), (0x4BFF_FFFF, 1)] {
        upgrade(&mut world, oid, id);
        assert_eq!(
            result(&find_ex_opcode(&mut rx, opcodes::EX_UPGRADE_SYSTEM_RESULT).unwrap()),
            (0, 0)
        );
    }
    assert!(find(&world, NECKLACE).is_some());
    assert_eq!(inventory::count_of(&world, P, MATERIAL), 199);
}

fn normal_recipe(world: &mut World) {
    world.data.equipment_upgrade_normal.upgrades.insert(
        1,
        EquipmentUpgradeNormal {
            id: 1,
            kind: 1,
            commission: 1_000_000,
            chance: 50.0,
            initial_item: Some(UpgradeItem {
                id: NECKLACE,
                count: 1,
                enchant: 0,
            }),
            on_success: vec![UpgradeItem {
                id: NECKLACE_2,
                count: 1,
                enchant: 2,
            }],
            on_failure: vec![UpgradeItem {
                id: BLESSING,
                count: 1,
                enchant: 0,
            }],
            ..Default::default()
        },
    );
}

fn normal(world: &mut World, oid: i32, kind: i32) {
    let body: Vec<u8> = [oid, kind, 1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    on_packet(
        world,
        1,
        ex_packet(exop::EX_UPGRADE_SYSTEM_NORMAL_REQUEST, &body),
    );
}

/// The normal result's (result, upgrade id, success, items as (id, enchant)).
fn normal_result(pkt: &[u8]) -> (i16, i32, u8, Vec<(i32, i32)>) {
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    let res = r.read_i16().unwrap();
    let id = r.read_i32().unwrap();
    let success = r.read_u8().unwrap();
    let n = r.read_i32().unwrap();
    let items = (0..n)
        .map(|_| {
            r.read_i32();
            let item = (r.read_i32().unwrap(), r.read_i32().unwrap());
            r.read_i32();
            item
        })
        .collect();
    (res, id, success, items)
}

/// **A won normal upgrade gives the success item at its enchant, with an
/// item list; a lost one the failure item. Both answer success with the
/// type as the id.**
#[test]
fn a_normal_upgrade_rolls_for_the_success_items() {
    let (mut world, mut rx) = world();
    normal_recipe(&mut world);
    let oid = give(&mut world, NECKLACE, 0);
    world.force_roll(400_000);
    normal(&mut world, oid, 1);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| p[0] == ITEM_LIST));
    let pkt = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_UPGRADE_SYSTEM_NORMAL_RESULT))
        .unwrap();
    assert_eq!(normal_result(pkt), (1, 1, 1, vec![(NECKLACE_2, 2)]));
    assert_eq!(find(&world, NECKLACE_2).unwrap().enchant_level, 2);
    assert!(find(&world, NECKLACE).is_none());
    assert_eq!(inventory::adena(&world, P), 4_000_000);

    let oid = give(&mut world, NECKLACE, 0);
    world.force_roll(600_000);
    normal(&mut world, oid, 1);
    let out = drain(&mut rx);
    assert!(!out.iter().any(|p| p[0] == ITEM_LIST));
    let pkt = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_UPGRADE_SYSTEM_NORMAL_RESULT))
        .unwrap();
    assert_eq!(normal_result(pkt), (1, 1, 1, vec![(BLESSING, 0)]));
}

/// **The normal upgrade destroys the item it was sent, whatever it is,
/// once the recipe's item is in the bag; a wrong type answers `FAIL`.**
#[test]
fn a_normal_upgrade_destroys_the_item_sent() {
    let (mut world, mut rx) = world();
    normal_recipe(&mut world);
    give(&mut world, NECKLACE, 7);
    let sword = give(&mut world, SWORD, 0);
    normal(&mut world, sword, 2);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UPGRADE_SYSTEM_NORMAL_RESULT).unwrap();
    assert_eq!(normal_result(&pkt), (0, 0, 0, vec![]));

    world.force_roll(600_000);
    normal(&mut world, sword, 1);
    assert!(find(&world, SWORD).is_none());
    assert!(find(&world, NECKLACE).is_some());
    assert_eq!(inventory::count_of(&world, P, BLESSING), 1);
    drain(&mut rx);
}
