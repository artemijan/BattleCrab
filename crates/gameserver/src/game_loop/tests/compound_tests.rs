//! R8: the compound window. Two Topaz (Lv. 1) (38850, a non-stackable
//! jewel) make a Topaz (Lv. 2) (38851) on a 33% roll and give one Topaz
//! (Lv. 1) back on a miss.

use super::*;

use data::model::components::commerce::{CompoundRequest, EnchantRequest};
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{opcodes, sm_ids};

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
    world.data.item_data = data::dist::items_owned();
    world.data.combination_items =
        data::combination_items::CombinationItemsData::load_from(data::DIST_GAME).into();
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

/// One packet of the compound window.
fn compound(world: &mut World, op: u16, oids: &[i32]) {
    send_ex(world, CID, op, &oid_body(oids));
}

fn load_both(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) {
    compound(world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[TOPAZ_A]);
    assert!(got(&drain(rx), opcodes::EX_ENCHANT_ONE_OK));
    compound(world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_B]);
    assert!(got(&drain(rx), opcodes::EX_ENCHANT_TWO_OK));
}

#[test]
fn a_successful_try_turns_two_into_the_next_level() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    assert!(crate::game_loop::helpers::has_item_request(&world, PLAYER));
    world.force_rolls([0]);
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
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

/// `addItem`'s over-capacity drop: a result that leaves the bag past its slot
/// limit lands on the ground at the player's feet, unless it cannot be dropped
/// (`item.isDropable()`): then it stays, over the limit.
#[test]
fn only_a_droppable_result_leaves_a_full_bag() {
    for (jewel, result, dropped) in [(TOPAZ_4, TOPAZ_5, true), (TOPAZ, TOPAZ_2, false)] {
        let (mut world, mut rx) = compound_world_with(jewel);
        load_both(&mut world, &mut rx);
        world.cfg.character.inventory_max_no_dwarf = 1;
        world.cfg.character.inventory_max_dwarf = 1;
        world.force_rolls([0]);
        compound(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
        let out = drain(&mut rx);
        assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1), "{result}");
        assert_eq!(
            has_sm(&out, sm_ids::YOU_HAVE_DROPPED_S1),
            dropped,
            "{result}"
        );
        assert_eq!(
            item_count(&world, PLAYER, result),
            i64::from(!dropped),
            "{result} in the bag"
        );
        let mut grounded = false;
        world
            .objects
            .for_each_mut::<(&data::model::components::commerce::GroundItem,)>(|(g,)| {
                grounded |= g.item_id == result;
            });
        assert_eq!(grounded, dropped, "{result} on the ground");
    }
}

#[test]
fn a_failed_try_gives_the_failure_reward() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    // 0.34 * 100 > 33.
    world.force_rolls([340_000]);
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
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
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[TOPAZ_A]);
    drain(&mut rx);
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_A]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_TWO_FAIL));
    // And the try refuses it too, closing the window.
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_FAIL));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 2);
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

/// The first slot refuses an item no combination starts with, and any item
/// while another item window is open. Neither leaves a request behind.
#[test]
fn a_refused_first_item_opens_no_request() {
    let (mut world, mut rx) = compound_world();
    let mut refused = |world: &mut World, item: i32| {
        compound(world, exop::REQUEST_NEW_ENCHANT_PUSH_ONE, &[item]);
        got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_FAIL)
            && !world.objects.has_component::<CompoundRequest>(&PLAYER)
    };
    assert!(refused(&mut world, ADENA_OID), "adena makes nothing");
    world
        .objects
        .add_components(&PLAYER, EnchantRequest::default());
    assert!(refused(&mut world, TOPAZ_A), "an enchant window is open");
}

#[test]
fn a_slot_empties_only_for_its_own_item_and_close_ends_it() {
    let (mut world, mut rx) = compound_world();
    load_both(&mut world, &mut rx);
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_ONE, &[TOPAZ_B]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_REMOVE_FAIL));
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_ONE, &[TOPAZ_A]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_ONE_REMOVE_OK));
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_REMOVE_TWO, &[TOPAZ_B]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_TWO_REMOVE_OK));
    let req = *world.comp::<CompoundRequest>(PLAYER);
    assert_eq!((req.item_one, req.item_two), (0, 0));
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_CLOSE, &[]);
    assert!(!world.objects.has_component::<CompoundRequest>(&PLAYER));
}

#[test]
fn retry_puts_both_items_back_at_once() {
    let (mut world, mut rx) = compound_world();
    compound(
        &mut world,
        exop::REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS,
        &[TOPAZ_A, TOPAZ_B],
    );
    assert!(got(
        &drain(&mut rx),
        opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_OK
    ));
    let req = *world.comp::<CompoundRequest>(PLAYER);
    assert_eq!((req.item_one, req.item_two), (TOPAZ_A, TOPAZ_B));
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_CLOSE, &[]);

    compound(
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
    world.player_mut(PLAYER).store_type = 1;
    // F112: the second slot's own failure, not the first's.
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_PUSH_TWO, &[TOPAZ_B]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(got(&out, opcodes::EX_ENCHANT_TWO_FAIL));
    assert!(!got(&out, opcodes::EX_ENCHANT_ONE_FAIL));
    compound(&mut world, exop::REQUEST_NEW_ENCHANT_TRY, &[]);
    assert!(got(&drain(&mut rx), opcodes::EX_ENCHANT_FAIL));
    assert_eq!(item_count(&world, PLAYER, TOPAZ), 2);
}
