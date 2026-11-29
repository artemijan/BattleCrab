use super::*;

use crate::data::item_data::LCOIN_ID;
use crate::db::{ItemRow, WorldExchangeRow};
use crate::game_loop::commerce::world_exchange as wx;
use crate::model::world_exchange::{NONE, OUT_TIME, REGISTERED, SOLD};
use crate::network::server_packets::{opcodes, sm_ids};
use commons::network::PacketReader;

const SELLER: i32 = 9871;
const BUYER: i32 = 9872;
/// Lesser Healing Potion, a stackable.
const POTION: i32 = 1060;
const POTION_OID: i32 = 0x4200_0001;
const ETC: i32 = 3;
const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 86_400_000;

struct Fixture {
    world: World,
    seller_rx: UnboundedReceiver<bytes::Bytes>,
    buyer_rx: UnboundedReceiver<bytes::Bytes>,
    db_rx: db::CmdRx,
}

fn exchange_world() -> Fixture {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    world.data.item_data = crate::data::dist::items_owned();
    world.id_pool = 0x4100_0000..0x4100_0200;
    world.forced_now_millis = Some(NOW);
    let mut seller_rx = ingame_player_access(&mut world, 1, SELLER, 0);
    let mut buyer_rx = ingame_player_access(&mut world, 2, BUYER, 0);
    give_item(&mut world, SELLER, 0x4200_0000, 57, 1_000_000);
    give_item(&mut world, SELLER, POTION_OID, POTION, 10);
    drain(&mut seller_rx);
    drain(&mut buyer_rx);
    drain_db(&mut db_rx);
    Fixture {
        world,
        seller_rx,
        buyer_rx,
        db_rx,
    }
}

fn ex_bodies(out: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    out.iter()
        .filter(|p| is_ex(p, sub))
        .map(|p| p[3..].to_vec())
        .collect()
}

/// `(item object id, amount, success)` of the three result packets.
fn result_of(body: &[u8]) -> (i32, i64, u8) {
    let mut r = PacketReader::new(body);
    (
        r.read_i32().unwrap(),
        r.read_i64().unwrap(),
        r.read_u8().unwrap(),
    )
}

fn item_list_body(category: i16, sort: u8, page: i32, ids: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i16(category);
    w.write_u8(sort);
    w.write_i32(page);
    w.write_i32(ids.len() as i32);
    for &id in ids {
        w.write_i32(id);
    }
    w.into_bytes()
}

fn register_body(price: i64, item_oid: i32, amount: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i64(price);
    w.write_i32(item_oid);
    w.write_i64(amount);
    w.into_bytes()
}

fn id_body(id: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i64(id);
    w.into_bytes()
}

fn count(world: &World, oid: i32, item_id: i32) -> i64 {
    crate::game_loop::character::inventory::count_of(world, oid, item_id)
}

fn stored_rows(cmds: &[db::DbCommand]) -> Vec<WorldExchangeRow> {
    cmds.iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreWorldExchange { rows } => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn stored_items(cmds: &[db::DbCommand]) -> Vec<(i32, ItemRow)> {
    cmds.iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreExchangeItem { owner_id, item } => Some((*owner_id, item.clone())),
            _ => None,
        })
        .collect()
}

fn deleted_items(cmds: &[db::DbCommand]) -> Vec<i32> {
    cmds.iter()
        .filter_map(|c| match c {
            db::DbCommand::DeleteItemRow { object_id } => Some(*object_id),
            _ => None,
        })
        .collect()
}

/// The client's item list request files the potion under ETC, then the
/// seller lists 4 of the 10 at 3 coins.
fn list_four(f: &mut Fixture) -> i64 {
    wx::handle_item_list(
        &mut f.world,
        1,
        &item_list_body(ETC as i16, 0, 0, &[POTION]),
    );
    let id = f.world.world_exchange.last_id;
    wx::handle_register_item(&mut f.world, 1, &register_body(3, POTION_OID, 4));
    id
}

/// A part of a stack is listed as a new item: the fee is the price times
/// 10000 adena, the stack shrinks, and the listing is written through.
#[test]
fn listing_part_of_a_stack() {
    let mut f = exchange_world();
    let id = list_four(&mut f);
    let out = drain(&mut f.seller_rx);
    assert_eq!(
        ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_REGI_ITEM)
            .iter()
            .map(|b| result_of(b))
            .collect::<Vec<_>>(),
        [(POTION_OID, 4, 1)]
    );
    assert_eq!(count(&f.world, SELLER, POTION), 6);
    assert_eq!(count(&f.world, SELLER, 57), 1_000_000 - 30_000);

    let l = f.world.world_exchange.listings[&id].clone();
    assert_ne!(l.item.object_id, POTION_OID, "a split is a new item");
    assert_eq!(
        (l.item.count, l.price, l.status, l.category, l.old_owner_id),
        (4, 3, REGISTERED, ETC, SELLER)
    );
    assert_eq!((l.start_time, l.end_time), (NOW, NOW + 14 * DAY));

    let cmds = drain_db(&mut f.db_rx);
    let items = stored_items(&cmds);
    assert_eq!(items.len(), 1);
    assert_eq!(
        (
            items[0].0,
            items[0].1.object_id,
            items[0].1.loc.as_str(),
            items[0].1.count
        ),
        (SELLER, l.item.object_id, "EXCHANGE", 4)
    );
    assert_eq!(stored_rows(&cmds).len(), 1);

    // The settle list shows it as registered.
    wx::handle_settle_list(&mut f.world, 1);
    let out = drain(&mut f.seller_rx);
    let settle = &ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_SETTLE_LIST)[0];
    let mut r = PacketReader::new(settle);
    assert_eq!((r.read_i32(), r.read_i64()), (Some(1), Some(id)));
}

/// Java checks the category only after the item has left the inventory:
/// with no item list first, the item is lost and no inventory update goes
/// out.
#[test]
fn an_item_without_a_category_is_lost() {
    let mut f = exchange_world();
    wx::handle_register_item(&mut f.world, 1, &register_body(3, POTION_OID, 10));
    let out = drain(&mut f.seller_rx);
    assert!(has_sm(&out, sm_ids::THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD));
    assert_eq!(
        result_of(&ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_REGI_ITEM)[0]),
        (-1, -1, 0)
    );
    assert!(!out.iter().any(|p| p[0] == 0x21), "no inventory update");
    assert_eq!(count(&f.world, SELLER, POTION), 0);
    assert_eq!(count(&f.world, SELLER, 57), 1_000_000, "no fee");
    assert!(f.world.world_exchange.listings.is_empty());
    let items = stored_items(&drain_db(&mut f.db_rx));
    assert_eq!(
        (items[0].1.object_id, items[0].1.loc.as_str()),
        (POTION_OID, "EXCHANGE")
    );
}

/// A buyer pays the price once, gets the item, and the seller's copy stays
/// sold; the seller is told and collects the coins less the fee.
#[test]
fn a_sale_and_its_payout() {
    let mut f = exchange_world();
    let id = list_four(&mut f);
    let listed = f.world.world_exchange.listings[&id].item;
    drain(&mut f.seller_rx);
    drain_db(&mut f.db_rx);

    // Short of coins.
    give_item(&mut f.world, BUYER, 0x4200_0010, LCOIN_ID, 2);
    wx::handle_buy_item(&mut f.world, 2, &id_body(id));
    let out = drain(&mut f.buyer_rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN
    ));

    give_item(&mut f.world, BUYER, 0x4200_0010, LCOIN_ID, 8);
    wx::handle_buy_item(&mut f.world, 2, &id_body(id));
    let out = drain(&mut f.buyer_rx);
    assert_eq!(count(&f.world, BUYER, LCOIN_ID), 7);
    assert_eq!(count(&f.world, BUYER, POTION), 4);
    assert_eq!(
        result_of(&ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_BUY_ITEM)[0]),
        (listed.object_id, 4, 1)
    );
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1_X_S2));
    assert_eq!(ex_bodies(&out, 0x20A).len(), 1, "the coin count");

    let sold = f.world.world_exchange.listings[&id].clone();
    assert_ne!(sold.item.object_id, listed.object_id, "the seller's copy");
    assert_eq!((sold.status, sold.item.count), (SOLD, 4));
    assert_eq!(sold.end_time, NOW + 120 * DAY);
    let seller_out = drain(&mut f.seller_rx);
    assert_eq!(
        ex_bodies(&seller_out, opcodes::EX_WORLD_EXCHANGE_SELL_COMPLETE_ALARM).len(),
        1
    );
    let cmds = drain_db(&mut f.db_rx);
    let items: Vec<(i32, i32, String)> = stored_items(&cmds)
        .into_iter()
        .map(|(owner, it)| (owner, it.object_id, it.loc))
        .collect();
    assert!(items.contains(&(SELLER, sold.item.object_id, "EXCHANGE".into())));
    assert!(items.contains(&(BUYER, listed.object_id, "INVENTORY".into())));

    // Someone else cannot collect it.
    wx::handle_settle_recv_result(&mut f.world, 2, &id_body(id));
    assert!(has_sm(&drain(&mut f.buyer_rx), sm_ids::NO_ITEM_FOUND));

    // 3 coins less round(0.15), held at 1.
    wx::handle_settle_recv_result(&mut f.world, 1, &id_body(id));
    let out = drain(&mut f.seller_rx);
    assert_eq!(
        result_of(&ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT)[0]),
        (sold.item.object_id, 4, 1)
    );
    assert_eq!(count(&f.world, SELLER, LCOIN_ID), 2);
    assert!(f.world.world_exchange.listings.is_empty());
    let cmds = drain_db(&mut f.db_rx);
    assert_eq!(deleted_items(&cmds), [sold.item.object_id]);
    assert_eq!(stored_rows(&cmds)[0].item_status, NONE);
}

/// A cancelled listing comes back into the stack it came from.
#[test]
fn cancelling_merges_back() {
    let mut f = exchange_world();
    let id = list_four(&mut f);
    let listed = f.world.world_exchange.listings[&id].item;
    drain(&mut f.seller_rx);
    drain_db(&mut f.db_rx);

    wx::handle_settle_recv_result(&mut f.world, 2, &id_body(id));
    assert!(has_sm(&drain(&mut f.buyer_rx), sm_ids::ITEM_OUT_OF_STOCK));

    wx::handle_settle_recv_result(&mut f.world, 1, &id_body(id));
    let out = drain(&mut f.seller_rx);
    assert_eq!(
        result_of(&ex_bodies(&out, opcodes::EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT)[0]),
        (listed.object_id, 4, 1)
    );
    assert_eq!(count(&f.world, SELLER, POTION), 10);
    assert!(f.world.world_exchange.listings.is_empty());
    let cmds = drain_db(&mut f.db_rx);
    assert_eq!(deleted_items(&cmds), [listed.object_id], "merged away");
}

/// The status check: a registered listing past its end expires into the
/// return period, and an expired one past that is closed and its item
/// destroyed.
#[test]
fn listings_expire() {
    let mut f = exchange_world();
    let id = list_four(&mut f);
    let item_oid = f.world.world_exchange.listings[&id].item.object_id;
    drain_db(&mut f.db_rx);

    let later = NOW + 14 * DAY;
    f.world.forced_now_millis = Some(later);
    wx::check_bid_status(&mut f.world);
    let l = f.world.world_exchange.listings[&id].clone();
    assert_eq!((l.status, l.end_time), (OUT_TIME, later + 120 * DAY));
    assert_eq!(
        stored_rows(&drain_db(&mut f.db_rx))[0].item_status,
        OUT_TIME
    );

    // The sell alarm at login.
    drain(&mut f.seller_rx);
    wx::check_player_sell_alarm(&f.world, 1, SELLER);
    assert_eq!(
        ex_bodies(
            &drain(&mut f.seller_rx),
            opcodes::EX_WORLD_EXCHANGE_SELL_COMPLETE_ALARM
        )
        .len(),
        1
    );

    f.world.forced_now_millis = Some(later + 120 * DAY);
    wx::check_bid_status(&mut f.world);
    assert!(f.world.world_exchange.listings.is_empty());
    let cmds = drain_db(&mut f.db_rx);
    assert_eq!(stored_rows(&cmds)[0].item_status, NONE);
    assert_eq!(deleted_items(&cmds), [item_oid]);
}

/// The boot load: ids carry on from the highest row, closed ones included,
/// and `getNextId` hands that one out again. Expired rows settle.
#[test]
fn the_boot_load() {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    world.forced_now_millis = Some(NOW);
    let row = |id: i64, oid: i32, status: i32, end_time: i64| WorldExchangeRow {
        world_exchange_id: id,
        item_object_id: oid,
        item_status: status,
        category_id: ETC,
        price: 5,
        old_owner_id: SELLER,
        start_time: 0,
        end_time,
    };
    let item = |oid: i32| {
        crate::model::inventory::ItemInstance::detached(oid, POTION, 1, 0)
            .to_row("EXCHANGE".into(), 0)
    };
    wx::on_loaded(
        &mut world,
        vec![
            row(2, 102, REGISTERED, NOW + DAY),
            row(3, 103, REGISTERED, NOW - 1),
            row(4, 104, SOLD, NOW - 1),
            row(5, 105, REGISTERED, NOW + DAY),
            row(9, 109, NONE, 0),
        ],
        // 105's item is missing.
        vec![item(102), item(103), item(104)],
    );
    let we = &world.world_exchange;
    assert_eq!(we.listings.keys().copied().collect::<Vec<_>>(), [2, 3]);
    assert_eq!(we.listings[&2].status, REGISTERED);
    assert_eq!(
        (
            we.listings[&3].status,
            we.listings[&3].end_time,
            we.listings[&3].has_changes
        ),
        (OUT_TIME, NOW + 120 * DAY, true)
    );
    assert_eq!(deleted_items(&drain_db(&mut db_rx)), [104]);
    assert_eq!(world.world_exchange.next_id(), 9);
}

/// With no ids, the item list shows what others listed in the category,
/// sorted; the lister does not see their own.
#[test]
fn the_category_list() {
    let mut f = exchange_world();
    let id = list_four(&mut f);
    drain(&mut f.seller_rx);

    wx::handle_item_list(&mut f.world, 1, &item_list_body(ETC as i16, 4, 0, &[]));
    let own = ex_bodies(
        &drain(&mut f.seller_rx),
        opcodes::EX_WORLD_EXCHANGE_ITEM_LIST,
    );
    let mut r = PacketReader::new(&own[0]);
    assert_eq!(
        (r.read_i16(), r.read_u8(), r.read_i32(), r.read_i32()),
        (Some(0), Some(0), Some(0), Some(0))
    );

    wx::handle_item_list(&mut f.world, 2, &item_list_body(ETC as i16, 4, 0, &[]));
    let other = ex_bodies(
        &drain(&mut f.buyer_rx),
        opcodes::EX_WORLD_EXCHANGE_ITEM_LIST,
    );
    let mut r = PacketReader::new(&other[0]);
    assert_eq!(
        (
            r.read_i16(),
            r.read_u8(),
            r.read_i32(),
            r.read_i32(),
            r.read_i64()
        ),
        (Some(ETC as i16), Some(0), Some(0), Some(1), Some(id))
    );

    // Sort 1 is no `WorldExchangeSortType`: Java throws, nothing is sent.
    wx::handle_item_list(&mut f.world, 2, &item_list_body(ETC as i16, 1, 0, &[]));
    assert!(
        ex_bodies(
            &drain(&mut f.buyer_rx),
            opcodes::EX_WORLD_EXCHANGE_ITEM_LIST
        )
        .is_empty()
    );

    wx::handle_average_price(&mut f.world, 2, &{
        let mut w = PacketWriter::new();
        w.write_i32(POTION);
        w.into_bytes()
    });
    let avg = ex_bodies(
        &drain(&mut f.buyer_rx),
        opcodes::EX_WORLD_EXCHANGE_AVERAGE_PRICE,
    );
    let mut r = PacketReader::new(&avg[0]);
    assert_eq!((r.read_i32(), r.read_i64()), (Some(POTION), Some(3)));
}

/// `ExBRVersion` goes out only with the exchange on.
#[test]
fn br_version_follows_the_switch() {
    let mut f = exchange_world();
    wx::handle_br_version(&f.world, 1);
    let out = ex_bodies(&drain(&mut f.seller_rx), opcodes::EX_BR_VERSION);
    assert_eq!(out[0].len(), 7);
    f.world.cfg.world_exchange.enabled = false;
    wx::handle_br_version(&f.world, 1);
    assert!(ex_bodies(&drain(&mut f.seller_rx), opcodes::EX_BR_VERSION).is_empty());
}
