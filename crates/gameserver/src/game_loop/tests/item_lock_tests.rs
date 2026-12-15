//! R12a: Java's item lock (`isProcessingItem`) and the manipulation checks
//! built on it.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::items::item_lock;
use crate::model::components::commerce::{EnchantRequest, ShapeShiftRequest, Trade};
use crate::model::components::social::AdenaDistribution;
use crate::network::server_packets::sm_ids;

const P: i32 = 7991;
const Q: i32 = 7992;
const SWORD: i32 = 1;
const SCROLL: i32 = 955;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>, i32, i32, i32) {
    let (mut world, ..) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_1000;
    let mut rx = ingame_player(&mut world, 1, P, 1000, 1000, -3000);
    let adena = inventory::add_inventory_item(&mut world, P, ADENA_ID, 1000).unwrap()[0];
    let sword = inventory::add_inventory_item(&mut world, P, SWORD, 1).unwrap()[0];
    let scroll = inventory::add_inventory_item(&mut world, P, SCROLL, 1).unwrap()[0];
    drain(&mut rx);
    (world, rx, adena, sword, scroll)
}

fn enchanting(world: &mut World, scroll: i32, item: i32) {
    world.objects.add_components(
        &P,
        EnchantRequest {
            scroll_oid: scroll,
            item_oid: item,
            ..Default::default()
        },
    );
}

fn drop_packet(oid: i32, count: i64) -> Vec<u8> {
    let mut p = vec![crate::network::client_packets::opcodes::REQUEST_DROP_ITEM];
    p.extend_from_slice(&oid.to_le_bytes());
    p.extend_from_slice(&count.to_le_bytes());
    for v in [1010i32, 1000, -3000] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

#[test]
fn an_enchant_holds_its_scroll_and_item() {
    let (mut world, _rx, adena, sword, scroll) = world();
    enchanting(&mut world, scroll, sword);
    assert!(item_lock::is_processing_item(&world, P, scroll));
    assert!(item_lock::is_processing_item(&world, P, sword));
    assert!(!item_lock::is_processing_item(&world, P, adena));
    assert!(!item_lock::is_processing_item(&world, P, 0));
    assert!(item_lock::check_item_manipulation(&world, P, sword, 1).is_none());
    assert!(!item_lock::validate_item_manipulation(&world, P, scroll));
    assert!(item_lock::check_item_manipulation(&world, P, adena, 10).is_some());
}

#[test]
fn a_split_holds_the_distributors_adena() {
    let (mut world, mut rx, adena, ..) = world();
    world.objects.add_components(
        &P,
        AdenaDistribution {
            distributor: P,
            players: vec![P],
            adena_oid: adena,
            adena_count: 1000,
        },
    );
    on_packet(&mut world, 1, drop_packet(adena, 10));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
    ));
    assert_eq!(adena_of(&world, P), 1000);
}

#[test]
fn an_appearance_window_holds_items_once_both_are_set() {
    let (mut world, _rx, _adena, sword, scroll) = world();
    world.objects.add_components(
        &P,
        ShapeShiftRequest {
            stone_oid: scroll,
            extract_oid: 0,
        },
    );
    assert!(!item_lock::is_processing_item(&world, P, scroll));
    world
        .objects
        .get_component_mut::<ShapeShiftRequest>(&P)
        .unwrap()
        .extract_oid = sword;
    assert!(item_lock::is_processing_item(&world, P, scroll));
    assert!(item_lock::is_processing_item(&world, P, sword));
}

#[test]
fn the_mount_item_and_bad_counts_are_refused() {
    let (mut world, _rx, adena, sword, _scroll) = world();
    assert!(item_lock::check_item_manipulation(&world, P, sword, 2).is_none());
    assert!(item_lock::check_item_manipulation(&world, P, adena, 1001).is_none());
    assert!(item_lock::check_item_manipulation(&world, P, adena, -1).is_none());
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .mount_collar_object_id = sword;
    assert!(!item_lock::validate_item_manipulation(&world, P, sword));
}

#[test]
fn losing_the_item_drops_the_request() {
    let (mut world, _rx, _adena, sword, scroll) = world();
    enchanting(&mut world, scroll, sword);
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .remove_by_object_id(scroll, 1);
    // Any packet of the owner: the requests go once it is handled.
    on_packet(&mut world, 1, ex_packet(0x7FFF, &[]));
    assert!(!world.objects.has_component::<EnchantRequest>(&P));
}

#[test]
fn the_tick_sweep_drops_it_too() {
    let (mut world, _rx, _adena, sword, scroll) = world();
    enchanting(&mut world, scroll, sword);
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .remove_item(SWORD, 1);
    item_lock::drop_requests_of_removed_sweep(&mut world);
    assert!(!world.objects.has_component::<EnchantRequest>(&P));
}

#[test]
fn a_partial_take_keeps_the_request() {
    let (mut world, _rx, adena, ..) = world();
    world.objects.add_components(
        &P,
        AdenaDistribution {
            distributor: P,
            players: vec![P],
            adena_oid: adena,
            adena_count: 1000,
        },
    );
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .remove_item(ADENA_ID, 10);
    item_lock::drop_requests_of_removed_sweep(&mut world);
    assert!(world.objects.has_component::<AdenaDistribution>(&P));
}

#[test]
fn a_held_item_cannot_be_offered_in_trade() {
    let (mut world, mut rx, _adena, sword, scroll) = world();
    let _q = ingame_player(&mut world, 2, Q, 1010, 1000, -3000);
    world.objects.add_components(
        &P,
        Trade {
            partner: Q,
            ..Default::default()
        },
    );
    world.objects.add_components(
        &Q,
        Trade {
            partner: P,
            ..Default::default()
        },
    );
    enchanting(&mut world, scroll, sword);
    let mut p = vec![crate::network::client_packets::opcodes::ADD_TRADE_ITEM];
    p.extend_from_slice(&0i32.to_le_bytes());
    p.extend_from_slice(&sword.to_le_bytes());
    p.extend_from_slice(&1i64.to_le_bytes());
    on_packet(&mut world, 1, p);
    assert!(has_sm(&drain(&mut rx), sm_ids::NOTHING_HAPPENED));
    assert!(
        world
            .objects
            .get_component::<Trade>(&P)
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn held_items_leave_the_lists() {
    let (mut world, _rx, adena, sword, scroll) = world();
    enchanting(&mut world, scroll, sword);
    let inv = world.objects.get_component::<Inventory>(&P).unwrap();
    let available: Vec<i32> = inv
        .unequipped_with_templates(&world.data.item_data)
        .filter(|(it, t)| item_lock::is_available(&world, P, it, t, true, true))
        .map(|(it, _)| it.object_id)
        .collect();
    assert_eq!(available, vec![adena]);
}
