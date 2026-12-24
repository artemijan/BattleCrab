//! R8: the compound window. Two Topaz (Lv. 1) (38850, a non-stackable
//! jewel) make a Topaz (Lv. 2) (38851) on a 33% roll and give one Topaz
//! (Lv. 1) back on a miss.

use super::*;

use crate::model::components::commerce::{CompoundRequest, EnchantRequest};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 8301;
const CID: u32 = 1;
const TOPAZ: i32 = 38850;
const TOPAZ_2: i32 = 38851;
const TOPAZ_A: i32 = 9701;
const TOPAZ_B: i32 = 9702;
const ADENA_OID: i32 = 9703;
/// Topaz (Lv. 4), not droppable, and the droppable Topaz (Lv. 5) two of them
/// make.
const TOPAZ_4: i32 = 38853;
const TOPAZ_5: i32 = 38854;

fn compound_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    compound_world_with(TOPAZ)
}

fn compound_world_with(jewel: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = crate::data::dist::items_owned();
    world.data.combination_items =
        crate::data::combination_items::CombinationItemsData::load_from(crate::data::DIST_GAME)
            .into();
    world.id_pool = 0x4500_0000..0x4500_0100;
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, TOPAZ_A, jewel, 1);
    give_item(&mut world, PLAYER, TOPAZ_B, jewel, 1);
    give_item(&mut world, PLAYER, ADENA_OID, 57, 100);
    drain(&mut rx);
    (world, rx)
}

fn oid_body(oids: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    for &o in oids {
        w.write_i32(o);
    }
    w.into_bytes()
}

fn send(world: &mut World, op: u16, oids: &[i32]) {
    on_packet(world, CID, ex_packet(op, &oid_body(oids)));
}

fn load_both(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) {
    send(world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[TOPAZ_A]);
    assert!(got(&drain(rx), opcodes::EX_ENCHANT_ONE_OK));
    send(world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_B]);
    assert!(got(&drain(rx), opcodes::EX_ENCHANT_TWO_OK));
}

#[test]
fn a_successful_try_turns_two_into_the_next_level() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    assert!(crate::game_loop::helpers::has_item_request(&world, PLAYER));
    world.forced_rolls.borrow_mut().extend([0]);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    let ok = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ENCHANT_SUCESS))
        .expect("ExEnchantSucess");
    assert_eq!(&ok[3..7], &TOPAZ_2.to_le_bytes());
    // `addItem(REWARD, …, true)`: "You have obtained $s1.", not "earned".
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 0);
    assert_eq!(item_count(&world, PLAYER, TOPAZ_2), 1);
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

/// `addItem`'s over-capacity drop: a droppable result that leaves the bag
/// past its slot limit lands on the ground at the player's feet. Two Topaz
/// (Lv. 4) make a Topaz (Lv. 5), which can be dropped.
#[test]
fn a_result_into_a_full_bag_is_dropped() {
    let (mut world, mut rx) = compound_world_with(TOPAZ_4);
    load_both(&mut world, &mut rx);
    world.cfg.character.inventory_max_no_dwarf = 1;
    world.cfg.character.inventory_max_dwarf = 1;
    world.forced_rolls.borrow_mut().extend([0]);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_DROPPED_S1));
    assert_eq!(item_count(&world, PLAYER, TOPAZ_5), 0);
    let mut grounded = false;
    world
        .objects
        .for_each_mut::<(&crate::model::components::commerce::GroundItem,)>(|(g,)| {
            grounded |= g.item_id == TOPAZ_5;
        });
    assert!(grounded, "the result is on the ground");
}

/// `item.isDropable()`: a result that cannot be dropped (Topaz Lv. 2) stays
/// in the bag, over the limit.
#[test]
fn an_undroppable_result_stays_in_a_full_bag() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    world.cfg.character.inventory_max_no_dwarf = 1;
    world.cfg.character.inventory_max_dwarf = 1;
    world.forced_rolls.borrow_mut().extend([0]);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_DROPPED_S1));
    assert_eq!(item_count(&world, PLAYER, TOPAZ_2), 1);
}

#[test]
fn a_failed_try_gives_the_failure_reward() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    // 0.34 * 100 > 33.
    world.forced_rolls.borrow_mut().extend([340_000]);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    let out = drain(&mut rx);
    let fail = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ENCHANT_FAIL))
        .expect("ExEnchantFail");
    assert_eq!(
        &fail[3..11],
        &[TOPAZ.to_le_bytes(), TOPAZ.to_le_bytes()].concat()[..]
    );
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 1);
    assert_eq!(item_count(&world, PLAYER, TOPAZ_2), 0);
}

#[test]
fn one_unstackable_item_cannot_fill_both_slots() {
    let (mut world, mut rx) = compound_world();
    send(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[TOPAZ_A]);
    drain(&mut rx);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_A]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_TWO_FAIL));
    // And the try refuses it too, closing the window.
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_FAIL));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 2);
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn an_item_with_no_combination_is_refused_and_closes_the_request() {
    let (mut world, mut rx) = compound_world();
    send(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[ADENA_OID]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_FAIL));
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn another_item_window_shuts_the_compound_out() {
    let (mut world, mut rx) = compound_world();
    world
        .objects
        .add_components(&PLAYER, EnchantRequest::default());
    send(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[TOPAZ_A]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_FAIL));
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn a_slot_empties_only_for_its_own_item_and_close_ends_it() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    send(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_ONE, &[TOPAZ_B]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_REMOVE_FAIL));
    send(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_ONE, &[TOPAZ_A]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_REMOVE_OK));
    send(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_TWO, &[TOPAZ_B]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_TWO_REMOVE_OK));
    let req = *world
        .objects
        .get_component::<CompoundRequest>(&PLAYER)
        .unwrap();
    assert_eq!((req.item_one, req.item_two), (0, 0));
    send(&mut world, exop::REQUEST_NEW_ENCHANT_CLOSE, &[]);
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn retry_puts_both_items_back_at_once() {
    let (mut world, mut rx) = compound_world();
    send(
        &mut world,
        exop::REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS,
        &[TOPAZ_A, TOPAZ_B],
    );
    assert!(got(
        &drain(&mut rx),
        opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_OK
    ));
    let req = *world
        .objects
        .get_component::<CompoundRequest>(&PLAYER)
        .unwrap();
    assert_eq!((req.item_one, req.item_two), (TOPAZ_A, TOPAZ_B));
    send(&mut world, exop::REQUEST_NEW_ENCHANT_CLOSE, &[]);

    send(
        &mut world,
        exop::REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS,
        &[TOPAZ_A, ADENA_OID],
    );
    assert!(got(
        &drain(&mut rx),
        opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_FAIL
    ));
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn a_private_store_is_refused_with_each_packets_own_failure() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    // F112: the second slot's own failure, not the first's.
    send(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_B]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(got(&out, opcodes::EX_ENCHANT_TWO_FAIL));
    assert!(!got(&out, opcodes::EX_ENCHANT_ONE_FAIL));
    send(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_FAIL));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 2);
}
