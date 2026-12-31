use super::*;

use data::model::inventory::{Inventory, OpenSlots, PaperdollSlot};

const PLAYER: i32 = 8101;
const CID: u32 = 1;

const IRON_BRACELET: i32 = 9589;
const BLUE_TALISMAN_PATK: i32 = 9914;
const BLUE_TALISMAN_MCRIT: i32 = 9915;
const RAINBOW_AGATHION_BRACELET: i32 = 9605;
const VIRGO_CHARM: i32 = 28745;
const RADIANT_BROOCH: i32 = 26474;
const VITAL_STONE: i32 = 26476;
const LONGBOW: i32 = 275;
const WOODEN_ARROW: i32 = 17;
const BONE_ARROW: i32 = 1341;
const HAND_CROSSBOW: i32 = 9217;
const BONE_BOLT: i32 = 9633;
const SHORT_SWORD: i32 = 1;
const INFINITY_BLADE: i32 = 6611;

fn items_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    with_dist_items(combat_test_world().0, PLAYER)
}

fn add(world: &mut World, oid: i32, item_id: i32) {
    give_item(world, PLAYER, oid, item_id, 1);
}

fn wear(world: &mut World, oid: i32) {
    let World { objects, data, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
    inv.equip_item(&data.item_data, oid, OpenSlots::BEFORE_ENTER_WORLD);
    inv.take_paperdoll_events();
}

fn is_worn(world: &World, oid: i32) -> bool {
    world.bag(PLAYER).paperdoll_slot_of(oid).is_some()
}

fn in_hand(world: &World, slot: PaperdollSlot) -> i32 {
    world.bag(PLAYER).paperdoll_item_id(slot)
}

#[test]
fn a_bracelet_or_brooch_coming_off_takes_its_run_with_it() {
    let (mut world, _rx) = items_world();
    let pieces = [
        (100, IRON_BRACELET),
        (101, BLUE_TALISMAN_PATK),
        (102, BLUE_TALISMAN_MCRIT),
        (110, RAINBOW_AGATHION_BRACELET),
        (111, VIRGO_CHARM),
        (120, RADIANT_BROOCH),
        (121, VITAL_STONE),
    ];
    for (oid, id) in pieces {
        add(&mut world, oid, id);
        wear(&mut world, oid);
    }
    for (oid, _) in pieces {
        assert!(is_worn(&world, oid), "{oid} is worn");
    }

    assert_eq!(world.bag_mut(PLAYER).unequip_item(101), vec![101]);
    assert!(is_worn(&world, 100), "the bracelet stays");
    assert!(is_worn(&world, 102), "the other talisman too");
    wear(&mut world, 101);

    let inv = world.bag_mut(PLAYER);
    let mut changed = inv.unequip_item(100);
    changed.sort_unstable();
    assert_eq!(
        changed,
        vec![100, 101, 102],
        "the bracelet and both talismans"
    );
    let mut changed = inv.unequip_item(110);
    changed.sort_unstable();
    assert_eq!(
        changed,
        vec![110, 111],
        "the agathion bracelet and its charm"
    );
    let mut changed = inv.unequip_item(120);
    changed.sort_unstable();
    assert_eq!(changed, vec![120, 121], "the brooch and its jewel");
    assert!(
        inv.equipped_object_ids().is_empty(),
        "nothing is left worn: {:?}",
        inv.equipped_object_ids()
    );
    let events = inv.take_paperdoll_events();
    assert_eq!(events.first().map(|e| e.item.object_id), Some(100));
    assert_eq!(events.len(), 7);
}

#[test]
fn destroying_a_worn_bracelet_unequips_its_talismans() {
    let (mut world, _rx) = items_world();
    for (oid, id) in [(100, IRON_BRACELET), (101, BLUE_TALISMAN_PATK)] {
        add(&mut world, oid, id);
        wear(&mut world, oid);
    }
    items::destroy_item_by_object_id(&mut world, PLAYER, 100, 1);
    let inv = world.bag(PLAYER);
    assert!(inv.by_object_id(100).is_none(), "the bracelet is gone");
    assert!(inv.by_object_id(101).is_some(), "the talisman is kept");
    assert!(inv.paperdoll_slot_of(101).is_none(), "…but not worn");
    assert!(
        inv.paperdoll_events().is_empty(),
        "the destroy settled every move"
    );
}

#[test]
fn a_bow_loads_its_arrows_and_unloads_them_when_put_away() {
    let (mut world, _rx) = items_world();
    add(&mut world, 200, LONGBOW);
    add(&mut world, 201, WOODEN_ARROW);
    add(&mut world, 202, BONE_ARROW);
    add(&mut world, 203, SHORT_SWORD);

    items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PaperdollSlot::RHand), LONGBOW);
    assert_eq!(
        in_hand(&world, PaperdollSlot::LHand),
        BONE_ARROW,
        "the D-grade arrows match the D-grade bow"
    );

    items::use_equippable_item_now(&mut world, CID, PLAYER, 203);
    assert_eq!(in_hand(&world, PaperdollSlot::RHand), SHORT_SWORD);
    assert_eq!(
        in_hand(&world, PaperdollSlot::LHand),
        0,
        "no arrows beside a sword"
    );

    items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PaperdollSlot::LHand), BONE_ARROW);
    items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PaperdollSlot::RHand), 0);
    assert_eq!(
        in_hand(&world, PaperdollSlot::LHand),
        0,
        "putting the bow away unloads it"
    );

    add(&mut world, 210, HAND_CROSSBOW);
    add(&mut world, 211, BONE_BOLT);
    items::use_equippable_item_now(&mut world, CID, PLAYER, 210);
    assert_eq!(in_hand(&world, PaperdollSlot::LHand), BONE_BOLT);
    items::use_equippable_item_now(&mut world, CID, PLAYER, 210);
    assert_eq!(in_hand(&world, PaperdollSlot::LHand), 0);
}

#[test]
fn a_hero_weapon_stays_off_anyone_but_a_hero() {
    let (mut world, mut rx) = items_world();
    add(&mut world, 300, INFINITY_BLADE);
    drain(&mut rx);

    items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert!(!is_worn(&world, 300), "a non-hero cannot");
    assert!(
        has_sm(
            &drain(&mut rx),
            network::server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE
        ),
        "and is told there is no slot"
    );

    world.player_mut(PLAYER).is_hero = true;
    items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert!(is_worn(&world, 300), "a hero can");
}

#[test]
fn nothing_goes_on_while_a_store_is_open() {
    let (mut world, _rx) = items_world();
    add(&mut world, 300, SHORT_SWORD);
    world.player_mut(PLAYER).store_type = 1;
    items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert!(!is_worn(&world, 300));
}

#[test]
fn destroying_by_id_takes_the_unworn_copy_first() {
    let (mut world, _rx) = items_world();
    add(&mut world, 400, SHORT_SWORD);
    add(&mut world, 401, SHORT_SWORD);
    wear(&mut world, 400);

    let inv = world.bag_mut(PLAYER);
    inv.remove_item(SHORT_SWORD, 1);
    assert!(inv.by_object_id(401).is_none(), "the spare went");
    assert_eq!(
        inv.paperdoll_slot_of(400),
        Some(PaperdollSlot::RHand as usize)
    );
    inv.remove_item(SHORT_SWORD, 1);
    assert!(inv.by_object_id(400).is_none(), "then the worn one");
}

#[test]
fn a_zero_slot_add_follows_auto_loot_slot_limit() {
    use crate::game_loop::stats::weight::{validate_capacity, validate_capacity_of};

    let (mut world, _rx) = items_world();
    add(&mut world, 500, SHORT_SWORD);
    add(&mut world, 501, SHORT_SWORD);
    world.cfg.character.inventory_max_no_dwarf = 1;
    world.cfg.character.inventory_max_dwarf = 1;

    world.cfg.character.auto_loot_slot_limit = true;
    assert!(!validate_capacity(&world, PLAYER, 0), "over the limit");
    world.cfg.character.auto_loot_slot_limit = false;
    assert!(validate_capacity(&world, PLAYER, 0), "no slot needed");
    assert!(!validate_capacity(&world, PLAYER, 1), "a new slot still is");

    world.cfg.character.inventory_max_quest_items = 0;
    assert!(
        !validate_capacity_of(&world, PLAYER, 1, true),
        "a quest item goes by the quest bag's limit"
    );
}

#[test]
fn a_full_pet_bag_still_takes_a_herb() {
    use crate::game_loop::servitor::pet::pet_inventory_has_room;
    use data::model::inventory::PetInventory;

    let (mut world, _rx) = items_world();
    world
        .objects
        .add_components(&PLAYER, (PetInventory(Inventory::default()),));
    let herb = world
        .data
        .item_data
        .all()
        .find(|t| t.ex_immediate_effect)
        .map(|t| t.item_id)
        .expect("the dist has herbs");
    world.cfg.npc.inventory_maximum_pet = 1;
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<PetInventory>(&PLAYER)
            .unwrap()
            .0
            .add_item(&data.item_data, 600, SHORT_SWORD, 1);
    }
    assert!(!pet_inventory_has_room(&world, PLAYER, SHORT_SWORD));
    assert!(pet_inventory_has_room(&world, PLAYER, herb));
}
