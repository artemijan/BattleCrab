//! Java's transaction-request state (`_activeRequester` / `_requestExpireTime`)
//! and the trade built on it: `TradeRequest`, `AnswerTradeRequest`,
//! `AddTradeItem`, `TradeDone` and `TradeList.doExchange`.

use super::*;
use crate::game_loop::character::inventory;
use crate::model::components::commerce::Trade;
use crate::model::inventory::Inventory;
use crate::network::client_packets::opcodes as cop;
use crate::network::server_packets::{opcodes, sm_ids};

const A: i32 = 9800;
const B: i32 = 9801;
const C: i32 = 9802;

fn one_int(op: u8, v: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(op);
    w.write_i32(v);
    w.into_bytes()
}

fn add(oid: i32, n: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::ADD_TRADE_ITEM);
    w.write_i32(0);
    w.write_i32(oid);
    w.write_i64(n);
    w.into_bytes()
}

/// Three players side by side; A holds 10 Crystal D, B 10 Crystal C.
fn traders() -> (World, [UnboundedReceiver<bytes::Bytes>; 3]) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a = ingame_player_access(&mut world, 1, A, 0);
    let mut b = ingame_player_access(&mut world, 2, B, 0);
    let mut c = ingame_player_access(&mut world, 3, C, 0);
    inventory::add_inventory_item(&mut world, A, 1458, 10).unwrap();
    inventory::add_inventory_item(&mut world, B, 1459, 10).unwrap();
    drain(&mut a);
    drain(&mut b);
    drain(&mut c);
    (world, [a, b, c])
}

/// A asks B and B accepts: both windows open.
fn open_trade(world: &mut World) {
    on_packet(world, 1, one_int(cop::TRADE_REQUEST, B));
    on_packet(world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    assert!(world.objects.has_component::<Trade>(&A));
    assert!(world.objects.has_component::<Trade>(&B));
}

fn count(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .count_of(item_id)
}

fn trade_done_sent(out: &[Vec<u8>], success: bool) -> bool {
    out.iter()
        .any(|p| p.len() == 5 && p[0] == opcodes::TRADE_DONE && p[1] == u8::from(success))
}

#[test]
fn a_trade_request_runs_out_after_fifteen_seconds() {
    let (mut world, [_a, mut b, _c]) = traders();
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, B));
    world.tick += 151;
    drain(&mut b);

    on_packet(&mut world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));

    let out = drain(&mut b);
    assert!(trade_done_sent(&out, false));
    assert!(has_sm(&out, sm_ids::THAT_PLAYER_IS_NOT_ONLINE));
    assert!(!world.objects.has_component::<Trade>(&A));
    assert!(!world.objects.has_component::<Trade>(&B));
}

#[test]
fn a_pending_request_keeps_both_sides_busy() {
    let (mut world, [mut a, _b, mut c]) = traders();
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, B));
    drain(&mut a);

    // B has a request waiting on them.
    on_packet(&mut world, 3, one_int(cop::TRADE_REQUEST, B));
    assert!(has_sm(
        &drain(&mut c),
        sm_ids::C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER
    ));
    // A's own request runs for 15 seconds.
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, C));
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE
    ));
    // And a friend invite to B finds them on another task.
    let mut w = PacketWriter::new();
    w.write_string(&format!("P{B}"));
    crate::game_loop::social::friends::handle_request_friend_invite(&mut world, 3, &w.into_bytes());
    assert!(has_sm(
        &drain(&mut c),
        sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER
    ));
}

#[test]
fn a_confirmed_trade_takes_no_more_items() {
    let (mut world, [_a, mut b, _c]) = traders();
    open_trade(&mut world);
    drain(&mut b);

    on_packet(&mut world, 1, one_int(cop::TRADE_DONE, 1));
    let out = drain(&mut b);
    assert!(has_sm(&out, sm_ids::C1_HAS_CONFIRMED_THE_TRADE));
    assert!(out.iter().any(|p| p == &[opcodes::TRADE_PRESS_OTHER_OK]));

    let crystal = item_oid(&world, B, 1459);
    on_packet(&mut world, 2, add(crystal, 1));
    assert!(has_sm(
        &drain(&mut b),
        sm_ids::YOU_MAY_NO_LONGER_ADJUST_ITEMS_IN_THE_TRADE_BECAUSE_THE_TRADE_HAS_BEEN_CONFIRMED
    ));
    assert!(
        world
            .objects
            .get_component::<Trade>(&B)
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn a_full_bag_fails_the_exchange_for_both() {
    let (mut world, [mut a, mut b, _c]) = traders();
    open_trade(&mut world);
    let (a_crystal, b_crystal) = (item_oid(&world, A, 1458), item_oid(&world, B, 1459));
    on_packet(&mut world, 1, add(a_crystal, 4));
    on_packet(&mut world, 2, add(b_crystal, 3));
    world.cfg.character.inventory_max_no_dwarf = 0;
    drain(&mut a);
    drain(&mut b);

    on_packet(&mut world, 1, one_int(cop::TRADE_DONE, 1));
    on_packet(&mut world, 2, one_int(cop::TRADE_DONE, 1));

    for rx in [&mut a, &mut b] {
        let out = drain(rx);
        assert!(has_sm(&out, sm_ids::YOUR_INVENTORY_IS_FULL));
        assert!(!has_sm(&out, sm_ids::YOUR_TRADE_WAS_SUCCESSFUL));
        assert!(trade_done_sent(&out, true));
    }
    assert_eq!((count(&world, A, 1458), count(&world, A, 1459)), (10, 0));
    assert_eq!((count(&world, B, 1458), count(&world, B, 1459)), (0, 10));
    assert!(!world.objects.has_component::<Trade>(&A));
    assert!(!world.objects.has_component::<Trade>(&B));
}

#[test]
fn a_successful_exchange_says_so_to_both() {
    let (mut world, [mut a, mut b, _c]) = traders();
    open_trade(&mut world);
    let crystal = item_oid(&world, A, 1458);
    on_packet(&mut world, 1, add(crystal, 4));
    drain(&mut a);
    drain(&mut b);

    on_packet(&mut world, 1, one_int(cop::TRADE_DONE, 1));
    on_packet(&mut world, 2, one_int(cop::TRADE_DONE, 1));

    for rx in [&mut a, &mut b] {
        let out = drain(rx);
        assert!(has_sm(&out, sm_ids::YOUR_TRADE_WAS_SUCCESSFUL));
        assert!(trade_done_sent(&out, true));
    }
    assert_eq!(count(&world, A, 1458), 6);
    assert_eq!(count(&world, B, 1458), 4);
}

#[test]
fn cancelling_closes_both_windows() {
    let (mut world, [mut a, mut b, _c]) = traders();
    open_trade(&mut world);
    drain(&mut a);
    drain(&mut b);

    on_packet(&mut world, 2, one_int(cop::TRADE_DONE, 0));

    for rx in [&mut a, &mut b] {
        let out = drain(rx);
        assert!(has_sm(&out, sm_ids::C1_HAS_CANCELLED_THE_TRADE));
        assert!(trade_done_sent(&out, false));
    }
    assert!(!world.objects.has_component::<Trade>(&A));
    assert!(!world.objects.has_component::<Trade>(&B));
}
