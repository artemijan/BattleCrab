//! The private store search and its sale history
//! (`PrivateStoreHistoryManager`, `ExRequestPrivateStoreSearchList`).

use super::*;
use crate::db::ItemTransactionRow;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::store_review;
use crate::model::components::commerce::{PrivateStore, StoreItem};
use crate::model::inventory::Inventory;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const SELLER: i32 = 5001;
const BUYER: i32 = 5002;
const CRYSTAL: i32 = 1458;
const NOW: i64 = 1_793_787_320_123;

struct Setup {
    world: World,
    db_rx: db::CmdRx,
    buyer_rx: UnboundedReceiver<bytes::Bytes>,
    crystal: i32,
}

/// A seller with 4 D-grade crystals at 100 each, and a buyer with adena.
fn setup() -> Setup {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    world.cfg.general.store_review_limit = 30;
    world.cfg.general.store_review_cache_time = 5000;
    world.id_pool = 0x4100_0000..0x4100_0200;
    let _seller_rx = ingame_player(&mut world, 1, SELLER, 100, 200, -30);
    let buyer_rx = ingame_player(&mut world, 2, BUYER, 120, 200, 0);
    inventory::add_inventory_item(&mut world, SELLER, CRYSTAL, 4).unwrap();
    inventory::add_inventory_item(&mut world, BUYER, 57, 1000).unwrap();
    let crystal = world
        .objects
        .get_component::<Inventory>(&SELLER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == CRYSTAL)
        .unwrap()
        .object_id;
    world.objects.add_components(
        &SELLER,
        PrivateStore {
            items: vec![StoreItem {
                object_id: crystal,
                item_id: CRYSTAL,
                count: 4,
                price: 100,
                enchant: 0,
            }],
            title: "crystals".into(),
            packaged: false,
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&SELLER)
        .unwrap()
        .store_type = 1;
    Setup {
        world,
        db_rx,
        buyer_rx,
        crystal,
    }
}

fn buy(world: &mut World, crystal: i32, count: i64) {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
    w.write_i32(SELLER);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(count);
    w.write_i64(100);
    on_packet(world, 2, w.into_bytes());
}

fn search_body(word: &str, store: i8, item: i8, sub: i8, collection: i8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_sized_string(word);
    w.write_u8(store as u8);
    w.write_u8(item as u8);
    w.write_u8(sub as u8);
    w.write_u8(collection as u8);
    w.into_bytes()
}

fn search(world: &mut World, body: &[u8], now: i64) {
    store_review::handle_search_list_at(world, 2, body, now);
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn i64_at(p: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(p[at..at + 8].try_into().unwrap())
}

/// Each `ExPrivateStoreSearchItem`'s (page, max page, lines).
fn item_pages(out: &[Vec<u8>]) -> Vec<(u8, u8, i32)> {
    out.iter()
        .filter(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_ITEM))
        .map(|p| (p[3], p[4], i32_at(p, 5)))
        .collect()
}

/// Each `ExPrivateStoreSearchHistory`'s (page, max page, lines).
fn history_pages(out: &[Vec<u8>]) -> Vec<(u8, u8, i32)> {
    out.iter()
        .filter(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_HISTORY))
        .map(|p| (p[3], p[4], i32_at(p, 5)))
        .collect()
}

fn row(item_id: i32, created_time: i64, price: i64, count: i64) -> ItemTransactionRow {
    ItemTransactionRow {
        created_time,
        item_id,
        transaction_type: 0,
        enchant_level: 0,
        price,
        count,
    }
}

#[test]
fn a_sale_is_recorded_with_its_total() {
    let Setup {
        mut world,
        mut db_rx,
        crystal,
        ..
    } = setup();
    drain_db(&mut db_rx);
    buy(&mut world, crystal, 3);
    assert_eq!(world.store_history.len(), 1);
    let t = world.store_history[0];
    assert_eq!(
        (t.item_id, t.transaction_type, t.price, t.count),
        (CRYSTAL, 0, 300, 3)
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::InsertItemTransaction { row } if *row == t))
    );
}

#[test]
fn the_search_lists_the_store_and_the_item_history() {
    let Setup {
        mut world,
        mut buyer_rx,
        crystal,
        ..
    } = setup();
    buy(&mut world, crystal, 1);
    drain(&mut buyer_rx);
    search(&mut world, &search_body("CRYSTAL", 3, -1, -1, 0), NOW);
    let out = drain(&mut buyer_rx);
    assert_eq!(item_pages(&out), vec![(1, 1, 1)]);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_ITEM))
        .unwrap();
    // "P5001", then the owner, the kind, the price and the place.
    assert_eq!(i32_at(p, 21), SELLER);
    assert_eq!(p[25], 0, "a sell store");
    assert_eq!(i64_at(p, 26), 100);
    assert_eq!(
        (i32_at(p, 34), i32_at(p, 38), i32_at(p, 42)),
        (100, 200, -30)
    );
    assert_eq!(i32_at(p, 56), CRYSTAL);
    assert_eq!(i64_at(p, 61), 3, "the line's count left");
    assert_eq!(history_pages(&out), vec![(1, 1, 1)]);
    let h = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_HISTORY))
        .unwrap();
    assert_eq!(i32_at(h, 9), CRYSTAL);
    assert_eq!(i64_at(h, 15), 100, "the unit price");
    assert_eq!(i64_at(h, 23), 1);

    // No match: one empty page of each.
    search(&mut world, &search_body("sword", 3, -1, -1, 0), NOW);
    let out = drain(&mut buyer_rx);
    assert_eq!(item_pages(&out), vec![(1, 1, 0)]);
    assert_eq!(history_pages(&out), vec![(1, 1, 0)]);
}

#[test]
fn the_store_kind_and_category_filter() {
    let Setup {
        mut world,
        mut buyer_rx,
        ..
    } = setup();
    let lines = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, body: Vec<u8>| {
        search(world, &body, NOW);
        item_pages(&drain(rx))[0].2
    };
    drain(&mut buyer_rx);
    assert_eq!(
        lines(&mut world, &mut buyer_rx, search_body("", 0, -1, -1, 0)),
        1
    );
    assert_eq!(
        lines(&mut world, &mut buyer_rx, search_body("", 1, -1, -1, 0)),
        0
    );
    assert_eq!(
        lines(&mut world, &mut buyer_rx, search_body("", 2, -1, -1, 0)),
        0,
        "an unknown kind finds nothing"
    );
    assert_eq!(
        lines(&mut world, &mut buyer_rx, search_body("", 3, 0, -1, 0)),
        0,
        "a crystal is no equipment"
    );
    assert_eq!(
        lines(&mut world, &mut buyer_rx, search_body("", 3, 7, -1, 0)),
        1,
        "an unknown category finds everything"
    );
}

#[test]
fn the_open_stores_are_cached() {
    let Setup {
        mut world,
        mut buyer_rx,
        ..
    } = setup();
    world
        .objects
        .get_component_mut::<Player>(&SELLER)
        .unwrap()
        .store_type = 0;
    search(&mut world, &search_body("", 3, -1, -1, 0), NOW);
    assert_eq!(item_pages(&drain(&mut buyer_rx))[0].2, 0);
    world
        .objects
        .get_component_mut::<Player>(&SELLER)
        .unwrap()
        .store_type = 1;
    search(&mut world, &search_body("", 3, -1, -1, 0), NOW + 5000);
    assert_eq!(item_pages(&drain(&mut buyer_rx))[0].2, 0, "still cached");
    search(&mut world, &search_body("", 3, -1, -1, 0), NOW + 5001);
    assert_eq!(item_pages(&drain(&mut buyer_rx))[0].2, 1);
}

#[test]
fn the_history_keeps_the_newest_per_item_and_pages_by_119() {
    let Setup {
        mut world,
        mut buyer_rx,
        ..
    } = setup();
    world.cfg.general.store_review_limit = 250;
    for i in 0..260 {
        world.store_history.push(row(CRYSTAL, i, 10, 1));
    }
    world.store_history.push(row(57, 0, 10, 1));
    drain(&mut buyer_rx);
    search(&mut world, &search_body("", 3, -1, -1, 0), NOW);
    let out = drain(&mut buyer_rx);
    assert_eq!(
        history_pages(&out),
        vec![(1, 3, 120), (2, 3, 119), (3, 3, 11)],
        "250 crystal sales, not the adena one"
    );
    let first = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_HISTORY))
        .unwrap();
    // The newest comes first: the one at time 259, 1 at 10 each.
    assert_eq!(i64_at(first, 23), 1);
    assert_eq!(world.store_history.len(), 261, "the record itself is kept");
}

#[test]
fn the_statistics_rank_by_count_then_by_price() {
    let Setup {
        mut world,
        mut buyer_rx,
        ..
    } = setup();
    // Adena (bucket 9) is sold first, crystals (bucket 2) next, the same 5 in
    // all: the `HashMap` puts crystals first.
    world.store_history = vec![
        row(57, 1, 500, 5),
        row(CRYSTAL, 2, 300, 2),
        row(CRYSTAL, 3, 900, 3),
    ];
    drain(&mut buyer_rx);
    store_review::handle_statistics(&mut world, 2, &[]);
    let out = drain(&mut buyer_rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_STATISTICS))
        .expect("statistics");
    assert_eq!(i32_at(p, 3), 2);
    assert_eq!(i32_at(p, 7), 5, "the count");
    let size = i32_at(p, 11) as usize;
    assert_eq!(i32_at(p, 15 + 6), CRYSTAL);
    let second = 15 + size;
    assert_eq!(i32_at(p, second), 5);
    assert_eq!(i32_at(p, second + 4 + 4 + 6), 57);

    store_review::reset(&mut world);
    assert!(world.store_history.is_empty());
}

#[test]
fn the_weekly_reset_clears_the_record() {
    let Setup {
        mut world,
        mut db_rx,
        ..
    } = setup();
    world.store_history.push(row(CRYSTAL, 1, 10, 1));
    drain_db(&mut db_rx);
    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, true, false);
    assert!(world.store_history.is_empty());
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::TruncateItemTransactions))
    );
}

#[test]
fn the_requests_are_dispatched() {
    let Setup {
        mut world,
        mut buyer_rx,
        ..
    } = setup();
    drain(&mut buyer_rx);
    on_packet(
        &mut world,
        2,
        ex_packet(
            exop::EX_PRIVATE_STORE_SEARCH_LIST,
            &search_body("", 3, -1, -1, 0),
        ),
    );
    on_packet(
        &mut world,
        2,
        ex_packet(exop::EX_PRIVATE_STORE_SEARCH_STATISTICS, &[]),
    );
    let out = drain(&mut buyer_rx);
    assert_eq!(item_pages(&out).len(), 1);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_PRIVATE_STORE_SEARCH_STATISTICS))
    );
}
