//! `UseItem`'s gates, in Java's order: store mode, quest items, the
//! equipment-slot checks, and the GM's click on another player's item.

use super::*;
use crate::data::item_data::kinds::{ActionType, ItemKind};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{SLOT_DECO, SLOT_R_HAND};
use crate::game_loop::tests::skill_shield_tests::gear;
use crate::model::inventory::Inventory;

const PLAYER: i32 = 3001;

fn worn(world: &World, oid: i32, item: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .paperdoll_slot_of(item)
        .is_some()
}

/// A store owner is told why, and gets `ActionFailed`.
#[test]
fn a_store_owner_cannot_use_items() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7701, ItemKind::Weapon, SLOT_R_HAND));
    give_item(&mut world, PLAYER, 50_001, 7701, 1);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(50_001));
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOU_MAY_NOT_USE_ITEMS_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert!(!worn(&world, PLAYER, 50_001));
}

/// A quest item with a `default_action` is refused; one without is not
/// "used" by `UseItem` either way, but is not refused with the message.
#[test]
fn a_quest_item_with_an_action_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let mut acting = ItemTemplate::for_test();
    acting.item_id = 7702;
    acting.is_quest_item = true;
    acting.default_action = ActionType::Other;
    world.data.item_data.insert_for_test(acting);
    let mut inert = ItemTemplate::for_test();
    inert.item_id = 7703;
    inert.is_quest_item = true;
    world.data.item_data.insert_for_test(inert);
    give_item(&mut world, PLAYER, 50_002, 7702, 1);
    give_item(&mut world, PLAYER, 50_003, 7703, 1);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(50_002));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_USE_QUEST_ITEMS
    ));
    items::handle_use_item(&mut world, 1, &use_item_body(50_003));
    assert!(!has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_USE_QUEST_ITEMS
    ));
}

/// A talisman needs an open talisman slot (`getTalismanSlots() == 0`).
#[test]
fn a_talisman_needs_a_slot() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7704, ItemKind::Armor, SLOT_DECO));
    give_item(&mut world, PLAYER, 50_004, 7704, 1);
    // Before `EnterWorld`, `PlayerStat` reports the maximum slots.
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .entered_world = true;
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(50_004));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE
    ));
    assert!(!worn(&world, PLAYER, 50_004));
}

/// A GM's click on an item that is not theirs runs `//use_item`: the owner
/// puts it on, and the GM gets the owner's item list.
#[test]
fn a_gm_click_on_another_player_s_item_uses_it_for_them() {
    let (mut world, ..) = admin_world();
    let mut gm = ingame_player_access(&mut world, 1, 9930, 100);
    let _owner = ingame_player_access(&mut world, 2, 9931, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7701, ItemKind::Weapon, SLOT_R_HAND));
    give_item(&mut world, 9931, 50_005, 7701, 1);
    drain(&mut gm);

    items::handle_use_item(&mut world, 1, &use_item_body(50_005));
    assert!(worn(&world, 9931, 50_005), "the owner wears it");
    assert!(
        drain(&mut gm)
            .iter()
            // `GMViewItemList`.
            .any(|p| p[0] == 0x9A),
        "the GM sees the owner's list"
    );
}

/// `RequestUnEquipItem` says what came off ("$s1 has been unequipped."),
/// once, ahead of the `InventoryUpdate`.
#[test]
fn unequip_by_slot_says_the_item_came_off() {
    use crate::model::inventory::PaperdollSlot;

    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7705, ItemKind::Weapon, SLOT_R_HAND));
    give_item(&mut world, PLAYER, 50_006, 7705, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(50_006));
    assert!(worn(&world, PLAYER, 50_006));
    drain(&mut rx);

    let index = PaperdollSlot::RHand as i32;
    items::handle_request_un_equip_item(&mut world, 1, &index.to_le_bytes());
    assert!(!worn(&world, PLAYER, 50_006));
    let out = drain(&mut rx);
    let sm = server_packets::sm_ids::S1_HAS_BEEN_UNEQUIPPED;
    let at = |p: &Vec<u8>| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == sm;
    assert_eq!(out.iter().filter(|&p| at(p)).count(), 1);
    let line = out.iter().position(at).unwrap();
    let iu = out
        .iter()
        .position(|p| p[0] == 0x21)
        .expect("InventoryUpdate");
    assert!(line < iu, "the line comes first");
}
