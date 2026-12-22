//! `RequestDestroyItem` in Java's order (R12i): the count, store, request,
//! hero and worn-item branches, the closing message, and a GM's reach into
//! another player's bag.

use super::*;
use crate::data::item_data::SLOT_R_HAND;
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::tests::skill_shield_tests::gear;
use crate::model::inventory::Inventory;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
const ARROWS: i32 = 7821;
const SWORD: i32 = 7822;
const HERO_SWORD: i32 = 6611;

fn destroy(world: &mut World, oid: i32, count: i64) {
    let mut body = oid.to_le_bytes().to_vec();
    body.extend_from_slice(&count.to_le_bytes());
    items::handle_request_destroy_item(world, 1, &body);
}

fn count(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |i| i.count_of(item_id))
}

fn setup() -> (World, tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    let mut arrows = ItemTemplate::default();
    arrows.item_id = ARROWS;
    arrows.name = "Arrows".into();
    arrows.kind = ItemKind::Etc;
    arrows.is_stackable = true;
    world.data.item_data.insert_for_test(arrows);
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

/// A count of 0 is told it is wrong, and nothing goes.
#[test]
fn a_zero_count_is_refused_with_a_message() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    destroy(&mut world, 60_031, 0);
    assert_eq!(count(&world, PLAYER, ARROWS), 10);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT
    ));
}

/// The closing message names the item, with the count when more than one.
#[test]
fn the_destroyed_item_disappears_with_a_message() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    destroy(&mut world, 60_031, 4);
    assert_eq!(count(&world, PLAYER, ARROWS), 6);
    assert!(has_sm(&drain(&mut rx), sm_ids::S2_S1_S_DISAPPEARED));

    world.tick += 20; // past the Transaction flood protector
    destroy(&mut world, 60_031, 1);
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_HAS_DISAPPEARED));
}

/// A store owner cannot destroy.
#[test]
fn a_store_owner_cannot_destroy() {
    let (mut world, mut rx) = setup();
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    drain(&mut rx);
    destroy(&mut world, 60_031, 1);
    assert_eq!(count(&world, PLAYER, ARROWS), 10);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM
    ));
}

/// An undestroyable hero weapon gets the hero message.
#[test]
fn a_hero_weapon_has_its_own_refusal() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    destroy(&mut world, 60_033, 1);
    assert_eq!(count(&world, PLAYER, HERO_SWORD), 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::HERO_WEAPONS_CANNOT_BE_DESTROYED
    ));
}

/// A worn item comes off with its message before it goes.
#[test]
fn a_worn_item_is_unequipped_with_its_message() {
    let (mut world, mut rx) = setup();
    items::handle_use_item(&mut world, 1, &use_item_body(60_032));
    drain(&mut rx);
    destroy(&mut world, 60_032, 1);
    assert_eq!(count(&world, PLAYER, SWORD), 0);
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, sm_ids::S1_HAS_BEEN_UNEQUIPPED));
    assert!(has_sm(&pkts, sm_ids::S1_HAS_DISAPPEARED));
}

/// A GM's destroy of an object id in another player's bag goes through
/// `admin_delete_item`; a player's is refused.
#[test]
fn a_gm_can_destroy_another_player_s_item() {
    let (mut world, ..) = admin_world();
    let mut arrows = ItemTemplate::default();
    arrows.item_id = ARROWS;
    arrows.kind = ItemKind::Etc;
    arrows.is_stackable = true;
    world.data.item_data.insert_for_test(arrows);
    let _gm = ingame_player_access(&mut world, 1, 8930, 100);
    let _owner = ingame_player(&mut world, 2, 8931, 0, 0, 0);
    let mut stranger = ingame_player(&mut world, 3, 8932, 0, 0, 0);
    give_item(&mut world, 8931, 60_041, ARROWS, 10);
    drain(&mut stranger);

    let mut body = 60_041i32.to_le_bytes().to_vec();
    body.extend_from_slice(&3i64.to_le_bytes());
    items::handle_request_destroy_item(&mut world, 3, &body);
    assert_eq!(count(&world, 8931, ARROWS), 10, "a player cannot reach it");
    assert!(has_sm(
        &drain(&mut stranger),
        sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED
    ));

    destroy(&mut world, 60_041, 3);
    assert_eq!(count(&world, 8931, ARROWS), 7, "the GM's reach");
}

/// `Item.isDestroyable()`: an augmented item follows `AltAllowAugmentDestroy`.
#[test]
fn an_augmented_item_follows_alt_allow_augment_destroy() {
    let (mut world, mut rx) = setup();
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_augmentation(60_032, 0, 111, 222);
    world.cfg.character.alt_allow_augment_destroy = false;
    drain(&mut rx);
    destroy(&mut world, 60_032, 1);
    assert_eq!(count(&world, PLAYER, SWORD), 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED
    ));

    world.tick += 20; // past the Transaction flood protector
    world.cfg.character.alt_allow_augment_destroy = true;
    destroy(&mut world, 60_032, 1);
    assert_eq!(count(&world, PLAYER, SWORD), 0);
}
