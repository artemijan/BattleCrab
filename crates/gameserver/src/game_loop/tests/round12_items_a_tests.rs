//! Round 12, items A: `Inventory`'s paperdoll listeners, `equipItem`'s player
//! gates, `PlayerInventory`'s capacity and destroy rules, `PetInventory`'s
//! capacity. Real dist item templates throughout.

use super::*;

use crate::model::inventory::{Inventory, OpenSlots, PaperdollSlot};

const PLAYER: i32 = 8101;
const CID: u32 = 1;

const IRON_BRACELET: i32 = 9589; // rbracelet
const BLUE_TALISMAN_PATK: i32 = 9914; // deco1
const BLUE_TALISMAN_MCRIT: i32 = 9915; // deco1
const RAINBOW_AGATHION_BRACELET: i32 = 9605; // lbracelet
const VIRGO_CHARM: i32 = 28745; // agathion
const RADIANT_BROOCH: i32 = 26474; // brooch
const VITAL_STONE: i32 = 26476; // brooch_jewel
const LONGBOW: i32 = 275; // D-grade bow
const WOODEN_ARROW: i32 = 17; // no grade
const BONE_ARROW: i32 = 1341; // D grade
const HAND_CROSSBOW: i32 = 9217; // D-grade crossbow
const BONE_BOLT: i32 = 9633; // D grade
const SHORT_SWORD: i32 = 1; // rhand
const INFINITY_BLADE: i32 = 6611; // hero weapon

fn items_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.item_data = dist::items_owned();
    (world, db, l)
}

fn add(world: &mut World, owner: i32, oid: i32, item_id: i32) {
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&owner)
        .unwrap()
        .add_item(&data.item_data, oid, item_id, 1);
}

/// Equip straight on the model, every multi-slot run open, and forget the
/// moves (no listener is wanted for the setup).
fn wear(world: &mut World, owner: i32, oid: i32) {
    let World { objects, data, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&owner).unwrap();
    inv.equip_item(&data.item_data, oid, OpenSlots::BEFORE_ENTER_WORLD);
    inv.take_paperdoll_events();
}

fn slot_of(world: &World, owner: i32, oid: i32) -> Option<usize> {
    world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.paperdoll_slot_of(oid))
}

fn in_hand(world: &World, owner: i32, slot: PaperdollSlot) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&owner)
        .map_or(0, |inv| inv.paperdoll_item_id(slot))
}

/// `BraceletListener`, `AgathionBraceletListener`, `BroochListener`: the right
/// bracelet takes the talismans with it, the left one the agathions, the
/// brooch its jewels — and the change list names them all.
#[test]
fn a_bracelet_or_brooch_coming_off_takes_its_run_with_it() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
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
        add(&mut world, PLAYER, oid, id);
        wear(&mut world, PLAYER, oid);
    }
    for (oid, _) in pieces {
        assert!(slot_of(&world, PLAYER, oid).is_some(), "{oid} is worn");
    }

    let inv = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap();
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
    // Each came off as its own move, the bracelet first.
    let events = inv.take_paperdoll_events();
    assert_eq!(events.first().map(|e| e.item.object_id), Some(100));
    assert_eq!(events.len(), 7);
}

/// A talisman stays on while only another piece moves: the cascade is the
/// bracelet's alone.
#[test]
fn a_talisman_stays_while_the_bracelet_stays() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    for (oid, id) in [(100, IRON_BRACELET), (101, BLUE_TALISMAN_PATK)] {
        add(&mut world, PLAYER, oid, id);
        wear(&mut world, PLAYER, oid);
    }
    let inv = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap();
    assert_eq!(inv.unequip_item(101), vec![101]);
    assert!(inv.paperdoll_slot_of(100).is_some(), "the bracelet stays");
}

/// `Inventory.removeItem` unequips a worn piece before it leaves, and the
/// bracelet listener runs on that unequip too: destroying the bracelet leaves
/// the talismans in the bag, off the paperdoll.
#[test]
fn destroying_a_worn_bracelet_unequips_its_talismans() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    for (oid, id) in [(100, IRON_BRACELET), (101, BLUE_TALISMAN_PATK)] {
        add(&mut world, PLAYER, oid, id);
        wear(&mut world, PLAYER, oid);
    }
    crate::game_loop::items::destroy_item_by_object_id(&mut world, PLAYER, 100, 1);
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(inv.by_object_id(100).is_none(), "the bracelet is gone");
    assert!(inv.by_object_id(101).is_some(), "the talisman is kept");
    assert!(inv.paperdoll_slot_of(101).is_none(), "…but not worn");
    assert!(
        inv.paperdoll_events().is_empty(),
        "the destroy settled every move"
    );
}

/// `BowCrossRodListener`: a bow put on loads the first arrows of its grade
/// (the ungraded ones stay in the bag), and taking it off unloads them; a
/// crossbow does the same with bolts.
#[test]
fn a_bow_loads_its_arrows_and_unloads_them_when_put_away() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add(&mut world, PLAYER, 200, LONGBOW);
    add(&mut world, PLAYER, 201, WOODEN_ARROW);
    add(&mut world, PLAYER, 202, BONE_ARROW);
    add(&mut world, PLAYER, 203, SHORT_SWORD);

    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::RHand), LONGBOW);
    assert_eq!(
        in_hand(&world, PLAYER, PaperdollSlot::LHand),
        BONE_ARROW,
        "the D-grade arrows match the D-grade bow"
    );

    // A one-handed sword replaces the bow: its arrows come off with it.
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 203);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::RHand), SHORT_SWORD);
    assert_eq!(
        in_hand(&world, PLAYER, PaperdollSlot::LHand),
        0,
        "no arrows beside a sword"
    );

    // Back to the bow, then off by click.
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::LHand), BONE_ARROW);
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 200);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::RHand), 0);
    assert_eq!(
        in_hand(&world, PLAYER, PaperdollSlot::LHand),
        0,
        "putting the bow away unloads it"
    );

    add(&mut world, PLAYER, 210, HAND_CROSSBOW);
    add(&mut world, PLAYER, 211, BONE_BOLT);
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 210);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::LHand), BONE_BOLT);
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 210);
    assert_eq!(in_hand(&world, PLAYER, PaperdollSlot::LHand), 0);
}

/// `equipItem`: `!isGM() && !isHero() && item.isHeroItem()` puts nothing on,
/// and `useEquippableItem` answers "no equipment slot available".
#[test]
fn a_hero_weapon_stays_off_anyone_but_a_hero() {
    let (mut world, _db, _l) = items_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add(&mut world, PLAYER, 300, INFINITY_BLADE);
    drain(&mut rx);

    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert_eq!(slot_of(&world, PLAYER, 300), None, "a non-hero cannot");
    assert!(
        has_sm(
            &drain(&mut rx),
            crate::network::server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE
        ),
        "and is told there is no slot"
    );

    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .is_hero = true;
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert!(slot_of(&world, PLAYER, 300).is_some(), "a hero can");
}

/// `equipItem`'s `isInStoreMode()`: nothing goes on while a store is open.
#[test]
fn nothing_goes_on_while_a_store_is_open() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add(&mut world, PLAYER, 300, SHORT_SWORD);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    crate::game_loop::items::use_equippable_item_now(&mut world, CID, PLAYER, 300);
    assert_eq!(slot_of(&world, PLAYER, 300), None);
}

/// `PlayerInventory.destroyItemByItemId`: "Attempt to find non equipped
/// items" — taking one of an id the player wears a copy of takes the other
/// copy; the worn one goes only when it is the last.
#[test]
fn destroying_by_id_takes_the_unworn_copy_first() {
    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add(&mut world, PLAYER, 400, SHORT_SWORD);
    add(&mut world, PLAYER, 401, SHORT_SWORD);
    wear(&mut world, PLAYER, 400);

    let inv = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap();
    inv.remove_item(SHORT_SWORD, 1);
    assert!(inv.by_object_id(401).is_none(), "the spare went");
    assert_eq!(
        inv.paperdoll_slot_of(400),
        Some(PaperdollSlot::RHand as usize)
    );
    inv.remove_item(SHORT_SWORD, 1);
    assert!(inv.by_object_id(400).is_none(), "then the worn one");
}

/// `validateCapacity(slots, questItem)`: with `AutoLootSlotLimit` off, an add
/// that needs no slot is measured against the quest bag, so it fits a bag
/// already over its ordinary limit; with it on (the dist) it does not.
#[test]
fn a_zero_slot_add_follows_auto_loot_slot_limit() {
    use crate::game_loop::stats::weight::{validate_capacity, validate_capacity_of};

    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add(&mut world, PLAYER, 500, SHORT_SWORD);
    add(&mut world, PLAYER, 501, SHORT_SWORD);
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

/// `PetInventory.validateCapacity(item)`: a herb (`hasExImmediateEffect`)
/// needs no slot in a full pet bag.
#[test]
fn a_full_pet_bag_still_takes_a_herb() {
    use crate::game_loop::servitor::pet::pet_inventory_has_room;
    use crate::model::inventory::PetInventory;

    let (mut world, _db, _l) = items_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world
        .objects
        .add_components(&PLAYER, (PetInventory(Default::default()),));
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
