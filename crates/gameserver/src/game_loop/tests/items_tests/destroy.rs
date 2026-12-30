//! `RequestDestroyItem` in Java's order (R12i): the count, store, request,
//! hero and worn-item branches, the closing message, and a GM's reach into
//! another player's bag.

use super::*;
use data::item_data::SLOT_R_HAND;
use data::item_data::kinds::ItemKind;
use network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
const ARROWS: i32 = 7821;
const SWORD: i32 = 7822;
const HERO_SWORD: i32 = 6611;

/// `RequestDestroyItem` from client `client_id`.
fn destroy(world: &mut World, client_id: u32, oid: i32, count: i64) {
    let mut body = oid.to_le_bytes().to_vec();
    body.extend_from_slice(&count.to_le_bytes());
    send(world, client_id, cop::REQUEST_DESTROY_ITEM, body);
}

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    add_quest_items(&mut world, &[(ARROWS, "Arrows", false)]);
    world
        .data
        .item_data
        .insert_for_test(gear(SWORD, ItemKind::Weapon, SLOT_R_HAND));
    let mut hero = gear(HERO_SWORD, ItemKind::Weapon, SLOT_R_HAND);
    hero.trade_flags.destroyable = false;
    world.data.item_data.insert_for_test(hero);
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 60_031, ARROWS, 10);
    give_item(&mut world, PLAYER, 60_032, SWORD, 1);
    give_item(&mut world, PLAYER, 60_033, HERO_SWORD, 1);
    (world, rx)
}

/// Every refusal tells why and takes nothing.
#[test]
fn a_refused_destroy_takes_nothing() {
    type Prepare = fn(&mut World);
    fn nothing(_: &mut World) {}
    let cases: [(&str, i32, i64, i32, i64, Prepare, i16); 4] = [
        (
            "a count of 0",
            60_031,
            0,
            ARROWS,
            10,
            nothing,
            sm_ids::YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT,
        ),
        (
            "a store owner",
            60_031,
            1,
            ARROWS,
            10,
            |w| w.player_mut(PLAYER).store_type = 1,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        ),
        (
            "an undestroyable hero weapon",
            60_033,
            1,
            HERO_SWORD,
            1,
            nothing,
            sm_ids::HERO_WEAPONS_CANNOT_BE_DESTROYED,
        ),
        (
            "an augmented item at AltAllowAugmentDestroy = False",
            60_032,
            1,
            SWORD,
            1,
            |w| {
                w.cfg.character.alt_allow_augment_destroy = false;
                augment_sword(w);
            },
            sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED,
        ),
    ];
    for (label, oid, count, item_id, held, prepare, told) in cases {
        let (mut world, mut rx) = setup();
        prepare(&mut world);
        drain(&mut rx);
        destroy(&mut world, 1, oid, count);
        assert_eq!(item_count(&world, PLAYER, item_id), held, "{label}");
        assert!(has_sm(&drain(&mut rx), told), "{label}: told");
    }
}

fn augment_sword(world: &mut World) {
    world.bag_mut(PLAYER).set_augmentation(60_032, 0, 111, 222);
}

/// `Item.isDestroyable()`: at `AltAllowAugmentDestroy = True` an augmented item
/// goes like any other.
#[test]
fn an_augmented_item_is_destroyed_when_allowed() {
    let (mut world, _rx) = setup();
    augment_sword(&mut world);
    world.cfg.character.alt_allow_augment_destroy = true;
    destroy(&mut world, 1, 60_032, 1);
    assert_eq!(item_count(&world, PLAYER, SWORD), 0);
}

/// `destroyItemByItemId` of two of a non-stackable item with one unworn copy
/// destroys nothing (`INCORRECT_ITEM_COUNT_2`); the port used to take the one.
#[test]
fn a_short_non_stackable_destroy_takes_nothing() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    assert!(!inventory::destroy_item_by_item_id(
        &mut world, PLAYER, SWORD, 2
    ));
    assert_eq!(item_count(&world, PLAYER, SWORD), 1);
    assert!(has_sm(&drain(&mut rx), sm_ids::INCORRECT_ITEM_COUNT_2));
}

/// The closing message names the item, with the count when more than one, and
/// an `InventoryUpdate` goes out. An object id held nowhere changes nothing.
#[test]
fn the_destroyed_item_disappears_with_a_message() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    destroy(&mut world, 1, 60_031, 4);
    assert_eq!(item_count(&world, PLAYER, ARROWS), 6);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S2_S1_S_DISAPPEARED));
    assert!(has_opcode(&out, 0x21), "InventoryUpdate sent");

    destroy(&mut world, 1, 60_031, 1);
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_HAS_DISAPPEARED));

    destroy(&mut world, 1, 0x7fff_ffff, 1);
    assert_eq!(item_count(&world, PLAYER, ARROWS), 5, "unchanged");

    destroy(&mut world, 1, 60_031, 5);
    assert!(inv_item(&world, PLAYER, ARROWS).is_none(), "all gone");
}

/// A worn item comes off with its message before it goes.
#[test]
fn a_worn_item_is_unequipped_with_its_message() {
    let (mut world, mut rx) = setup();
    items::handle_use_item(&mut world, 1, &use_item_body(60_032));
    drain(&mut rx);
    destroy(&mut world, 1, 60_032, 1);
    assert_eq!(item_count(&world, PLAYER, SWORD), 0);
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, sm_ids::S1_HAS_BEEN_UNEQUIPPED));
    assert!(has_sm(&pkts, sm_ids::S1_HAS_DISAPPEARED));
}

/// A GM's destroy of an object id in another player's bag goes through
/// `admin_delete_item`; a player's is refused.
#[test]
fn a_gm_can_destroy_another_player_s_item() {
    let (mut world, ..) = admin_world();
    add_quest_items(&mut world, &[(ARROWS, "Arrows", false)]);
    let _gm = ingame_player_access(&mut world, 1, 8930, 100);
    let _owner = ingame_player(&mut world, 2, 8931, 0, 0, 0);
    let mut stranger = ingame_player(&mut world, 3, 8932, 0, 0, 0);
    give_item(&mut world, 8931, 60_041, ARROWS, 10);
    drain(&mut stranger);

    destroy(&mut world, 3, 60_041, 3);
    assert_eq!(
        item_count(&world, 8931, ARROWS),
        10,
        "a player cannot reach it"
    );
    assert!(has_sm(
        &drain(&mut stranger),
        sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED
    ));

    destroy(&mut world, 1, 60_041, 3);
    assert_eq!(item_count(&world, 8931, ARROWS), 7, "the GM's reach");
}
