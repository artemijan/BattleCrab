//! The compound window (`RequestNewEnchantPushOne` through
//! `RequestNewEnchantRetryToPutItems`).

use super::*;
use crate::data::combination_items_data::{CombinationItem, CombinationItemReward};
use crate::data::item_data::ADENA_ID;
use crate::data::item_data::template::ItemTemplate;
use crate::model::components::commerce::{CompoundRequest, EnchantRequest};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const P: i32 = 100;

/// A doll compounds with a second doll.
const DOLL: i32 = 72449;
const DOLL_2: i32 = 72450;
/// A rune compounds with a stack of fragments.
const RUNE: i32 = 94781;
const FRAGMENT: i32 = 94780;
const RUNE_2: i32 = 94782;
/// Starts no pair.
const PLAIN: i32 = 1;

fn reward(id: i32) -> Option<CombinationItemReward> {
    Some(CombinationItemReward {
        id,
        count: 1,
        enchant: 0,
    })
}

/// The world with `adena`, two dolls and a rune with three fragments.
/// Returns the object ids of the two dolls, the rune and the fragments.
fn window(adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>, [i32; 4]) {
    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x5100_0000..0x5100_0100;
    for (id, stackable) in [
        (ADENA_ID, true),
        (DOLL, false),
        (DOLL_2, false),
        (RUNE, false),
        (RUNE_2, false),
        (FRAGMENT, true),
        (PLAIN, false),
    ] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id: id,
            is_stackable: stackable,
            ..Default::default()
        });
    }
    world.data.combination_items.items = vec![
        CombinationItem {
            item_one: DOLL,
            item_two: DOLL,
            commission: 1000,
            chance: 70.0,
            on_success: reward(DOLL_2),
            on_failure: reward(DOLL),
            ..Default::default()
        },
        CombinationItem {
            item_one: RUNE,
            item_two: FRAGMENT,
            chance: 50.0,
            on_success: reward(RUNE_2),
            on_failure: Some(CombinationItemReward::default()),
            ..Default::default()
        },
    ];
    let mut rx = ingame_player(&mut world, 1, P, 0, 0, 0);
    if adena > 0 {
        inventory::add_inventory_item(&mut world, P, ADENA_ID, adena);
    }
    let mut oid = |id, n| inventory::add_inventory_item(&mut world, P, id, n).unwrap()[0];
    let oids = [oid(DOLL, 1), oid(DOLL, 1), oid(RUNE, 1), oid(FRAGMENT, 3)];
    drain(&mut rx);
    (world, rx, oids)
}

fn send(world: &mut World, op: u16, ints: &[i32]) {
    let body: Vec<u8> = ints.iter().flat_map(|v| v.to_le_bytes()).collect();
    on_packet(world, 1, ex_packet(op, &body));
}

fn got(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: i16) -> bool {
    drain(rx).iter().any(|p| is_ex(p, opcode))
}

fn request(world: &World) -> Option<CompoundRequest> {
    world.objects.get_component::<CompoundRequest>(&P).copied()
}

fn count(world: &World, id: i32) -> i64 {
    inventory::count_of(world, P, id)
}

/// **The first item opens the request only when a pair starts with it, and
/// not next to an open item request, this one included.**
#[test]
fn the_first_item_opens_the_request() {
    let (mut world, mut rx, [doll, _, _, fragment]) = window(0);
    send(&mut world, exop::EX_ENCHANT_ONE, &[fragment]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_FAIL));
    assert!(request(&world).is_none());

    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_OK));
    assert_eq!(request(&world).unwrap().item_one, doll);

    // A second first item is refused and the open request stays.
    send(&mut world, exop::EX_ENCHANT_ONE, &[fragment]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_FAIL));
    assert_eq!(request(&world).unwrap().item_one, doll);

    // So is one next to an enchant window.
    world.objects.remove_component::<CompoundRequest>(&P);
    world.objects.add_components(&P, EnchantRequest::default());
    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_FAIL));
    assert!(request(&world).is_none());
}

/// **The second item must complete a pair; a refused one stays in the
/// request. The same doll twice is refused, a stack of fragments is not
/// the same item.**
#[test]
fn the_second_item_completes_a_pair() {
    let (mut world, mut rx, [doll, doll_b, rune, fragment]) = window(0);
    send(&mut world, exop::EX_ENCHANT_TWO, &[doll_b]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_FAIL));

    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    drain(&mut rx);
    send(&mut world, exop::EX_ENCHANT_TWO, &[doll]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_FAIL));
    assert_eq!(request(&world).unwrap().item_two, doll);

    send(&mut world, exop::EX_ENCHANT_TWO, &[rune]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_FAIL));
    assert_eq!(request(&world).unwrap().item_two, rune);

    send(&mut world, exop::EX_ENCHANT_TWO, &[doll_b]);
    let out = drain(&mut rx);
    let ok = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ENCHANT_TWO_OK))
        .unwrap();
    assert_eq!(ok[3..], 0i32.to_le_bytes());

    // A rune and its fragments.
    world.objects.remove_component::<CompoundRequest>(&P);
    send(&mut world, exop::EX_ENCHANT_ONE, &[rune]);
    send(&mut world, exop::EX_ENCHANT_TWO, &[fragment]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_OK));
}

/// **A remove empties its slot; the request closes when the other slot is
/// empty too. A remove of an item not in the slot fails.**
#[test]
fn a_remove_empties_its_slot() {
    let (mut world, mut rx, [doll, doll_b, ..]) = window(0);
    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    send(&mut world, exop::EX_ENCHANT_TWO, &[doll_b]);
    drain(&mut rx);

    send(&mut world, exop::EX_ENCHANT_ONE_REMOVE, &[doll_b]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_REMOVE_FAIL));

    send(&mut world, exop::EX_ENCHANT_ONE_REMOVE, &[doll]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_ONE_REMOVE_OK));
    let req = request(&world).unwrap();
    assert_eq!((req.item_one, req.item_two), (0, doll_b));

    send(&mut world, exop::EX_ENCHANT_TWO_REMOVE, &[doll_b]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_REMOVE_OK));
    assert!(request(&world).is_none());

    send(&mut world, exop::EX_ENCHANT_TWO_REMOVE, &[doll_b]);
    assert!(got(&mut rx, opcodes::EX_ENCHANT_TWO_REMOVE_FAIL));
}

/// **In a private store the removes answer `ExEnchantOneFail` with the
/// store line.**
#[test]
fn a_store_refuses_with_the_first_slot_failure() {
    let (mut world, mut rx, [doll, ..]) = window(0);
    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    drain(&mut rx);
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .store_type = 1;
    send(&mut world, exop::EX_ENCHANT_TWO_REMOVE, &[doll]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_ENCHANT_ONE_FAIL)));
    assert!(request(&world).is_some());
}

/// **A won try gives the success reward first, then takes both items and
/// the commission, and closes the request.**
#[test]
fn a_won_try_gives_the_reward_and_takes_the_pair() {
    let (mut world, mut rx, [doll, doll_b, ..]) = window(5000);
    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    send(&mut world, exop::EX_ENCHANT_TWO, &[doll_b]);
    drain(&mut rx);
    world.force_roll(690_000);
    send(&mut world, exop::EX_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    let success = out
        .iter()
        .position(|p| is_ex(p, opcodes::EX_ENCHANT_SUCCESS))
        .unwrap();
    assert_eq!(out[success][3..7], DOLL_2.to_le_bytes());
    let obtained = out
        .iter()
        .position(|p| p[0] == opcodes::SYSTEM_MESSAGE && sm_id(p) == sm_ids::YOU_HAVE_OBTAINED_S1)
        .unwrap();
    assert!(obtained < success);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_SPENT_S1_ADENA));
    assert_eq!(count(&world, DOLL), 0);
    assert_eq!(count(&world, DOLL_2), 1);
    assert_eq!(count(&world, ADENA_ID), 4000);
    assert!(request(&world).is_none());
}

/// **A lost try answers `ExEnchantSucess` with the failure reward; an
/// empty reward gives nothing, and a stack loses one.**
#[test]
fn a_lost_try_gives_the_failure_reward() {
    let (mut world, mut rx, [_, _, rune, fragment]) = window(0);
    send(&mut world, exop::EX_ENCHANT_ONE, &[rune]);
    send(&mut world, exop::EX_ENCHANT_TWO, &[fragment]);
    drain(&mut rx);
    world.force_roll(510_000);
    send(&mut world, exop::EX_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    let success = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ENCHANT_SUCCESS))
        .unwrap();
    assert_eq!(success[3..11], [0u8; 8]);
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1));
    assert_eq!(count(&world, RUNE), 0);
    assert_eq!(count(&world, RUNE_2), 0);
    assert_eq!(count(&world, FRAGMENT), 2);
}

/// **Short of the commission, the try fails with the two ids and "Not
/// enough adena", takes nothing and closes the request.**
#[test]
fn a_try_short_of_the_commission_fails() {
    let (mut world, mut rx, [doll, doll_b, ..]) = window(999);
    send(&mut world, exop::EX_ENCHANT_ONE, &[doll]);
    send(&mut world, exop::EX_ENCHANT_TWO, &[doll_b]);
    drain(&mut rx);
    send(&mut world, exop::EX_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    let fail = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ENCHANT_FAIL))
        .unwrap();
    assert_eq!(fail[3..7], DOLL.to_le_bytes());
    assert_eq!(fail[7..11], DOLL.to_le_bytes());
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));
    assert_eq!(count(&world, DOLL), 2);
    assert_eq!(count(&world, ADENA_ID), 999);
    assert!(request(&world).is_none());

    // With no request the try fails with both ids 0.
    send(&mut world, exop::EX_ENCHANT_TRY, &[]);
    let fail = find_ex_opcode(&mut rx, opcodes::EX_ENCHANT_FAIL).unwrap();
    assert_eq!(fail[3..11], [0u8; 8]);
}

/// **The retry puts both items in at once; a pair it cannot find closes
/// the request. The close removes it.**
#[test]
fn the_retry_puts_both_items_back() {
    let (mut world, mut rx, [doll, doll_b, rune, _]) = window(0);
    send(
        &mut world,
        exop::EX_ENCHANT_RETRY_TO_PUT_ITEMS,
        &[doll, rune],
    );
    assert!(got(&mut rx, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEMS_FAIL));
    assert!(request(&world).is_none());

    send(
        &mut world,
        exop::EX_ENCHANT_RETRY_TO_PUT_ITEMS,
        &[doll, doll_b],
    );
    assert!(got(&mut rx, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEMS_OK));
    let req = request(&world).unwrap();
    assert_eq!((req.item_one, req.item_two), (doll, doll_b));

    send(&mut world, exop::EX_ENCHANT_CLOSE, &[]);
    assert!(request(&world).is_none());
}
