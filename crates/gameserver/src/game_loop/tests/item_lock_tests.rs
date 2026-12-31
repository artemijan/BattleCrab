//! R12a: Java's item lock (`isProcessingItem`) and the manipulation checks
//! built on it.

use super::*;
use crate::game_loop::items::item_lock;
use data::item_data::ADENA_ID;
use data::model::components::commerce::{EnchantRequest, ShapeShiftRequest, Trade};
use data::model::components::social::AdenaDistribution;
use network::server_packets::sm_ids;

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
    world.comp_mut::<ShapeShiftRequest>(P).extract_oid = sword;
    assert!(item_lock::is_processing_item(&world, P, scroll));
    assert!(item_lock::is_processing_item(&world, P, sword));
}

#[test]
fn the_mount_item_and_bad_counts_are_refused() {
    let (mut world, _rx, adena, sword, _scroll) = world();
    assert!(item_lock::check_item_manipulation(&world, P, sword, 2).is_none());
    assert!(item_lock::check_item_manipulation(&world, P, adena, 1001).is_none());
    assert!(item_lock::check_item_manipulation(&world, P, adena, -1).is_none());
    world.player_mut(P).mount_collar_object_id = sword;
    assert!(!item_lock::validate_item_manipulation(&world, P, sword));
}

/// The request goes once the owner's next packet, whatever it is, is handled,
/// or at the tick's sweep.
#[test]
fn losing_an_item_drops_the_request() {
    let packet: fn(&mut World) = |world| send_ex(world, 1, 0x7FFF, &[]);
    for (label, lost, then) in [
        ("the scroll, then a packet", SCROLL, packet),
        (
            "the sword, then the sweep",
            SWORD,
            item_lock::drop_requests_of_removed_sweep,
        ),
    ] {
        let (mut world, _rx, _adena, sword, scroll) = world();
        enchanting(&mut world, scroll, sword);
        world.bag_mut(P).remove_item(lost, 1);
        then(&mut world);
        let held = world.objects.has_component::<EnchantRequest>(&P);
        assert!(!held, "{label}");
    }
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
    world.bag_mut(P).remove_item(ADENA_ID, 10);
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
    let mut p = vec![network::client_packets::opcodes::ADD_TRADE_ITEM];
    p.extend_from_slice(&0i32.to_le_bytes());
    p.extend_from_slice(&sword.to_le_bytes());
    p.extend_from_slice(&1i64.to_le_bytes());
    on_packet(&mut world, 1, p);
    assert!(has_sm(&drain(&mut rx), sm_ids::NOTHING_HAPPENED));
    assert!(world.comp::<Trade>(P).items.is_empty());
}

#[test]
fn held_items_leave_the_lists() {
    let (mut world, _rx, adena, sword, scroll) = world();
    enchanting(&mut world, scroll, sword);
    let inv = world.bag(P);
    let available: Vec<i32> = inv
        .unequipped_with_templates(&world.data.item_data)
        .filter(|(it, t)| item_lock::is_available(&world, P, it, t, true, true))
        .map(|(it, _)| it.object_id)
        .collect();
    assert_eq!(available, vec![adena]);
}
