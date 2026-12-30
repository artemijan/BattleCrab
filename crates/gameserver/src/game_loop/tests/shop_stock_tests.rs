//! Buy-list stock and pricing (row 17) — the parts of `model/buylist/Product`
//! that are not in the XML: the price an undeclared `price` resolves to, and
//! the `count`/`restock_delay` shelf behind `decreaseCount`/`restock`.
//!
//! They run on one made-up list, read by the real loader.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::shop;
use crate::game_loop::scheduler::ScheduledTask;
use data::buy_list_data::BuyListData;
use data::item_data::kinds::EtcItemType;
use db::DbEvent;

const MERCHANT: i32 = 39001;
const LIST: i32 = 3900100;
/// No `price` in the list, reference price 7000, non-stackable.
const FANG: i32 = 50001;
/// Limited stock, no `price` either.
const SCROLL: i32 = 50002;
const SCROLL_STOCK: i64 = 5;
/// 60 minutes at ten ticks a second.
const RESTOCK_TICKS: u64 = 36_000;
/// Unlimited, with a `price` of its own.
const SHIELD: i32 = 50003;
/// A mercenary posting ticket (`etcitem_type="CASTLE_GUARD"`).
const TICKET: i32 = 50004;

const LIST_XML: &str = r#"<list baseTax="20">
    <npcs><npc>39001</npc></npcs>
    <item id="50001" />
    <item id="50002" count="5" restock_delay="60" />
    <item id="50003" price="300" />
    <item id="50004" />
</list>"#;

/// `quest_test_world` with [`MERCHANT`] serving [`LIST_XML`] to a rich player.
fn stock_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    for (item_id, price, is_stackable, etc_item_type) in [
        (FANG, 7_000, false, EtcItemType::Other),
        (SCROLL, 500, true, EtcItemType::Other),
        (SHIELD, 100, false, EtcItemType::Other),
        (TICKET, 50_000, true, EtcItemType::CastleGuard),
    ] {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                price,
                is_stackable,
                etc_item_type,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
    let file = format!("{}/{LIST}.xml", data::buy_list_data::BUYLISTS_DIR);
    world.data.buy_lists =
        crate::game_loop::testutils::with_datapack_files(&[(file.as_str(), LIST_XML)], |root| {
            BuyListData::load_from(root, &world.data.item_data, true, true)
        })
        .into();
    add_test_npc(&mut world, NPC_OID, MERCHANT, "Merchant", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 3001, 57, 10_000_000);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);
    (world, db_rx, rx)
}

/// The player buys `[(item, count)]` off the list, clear of the Transaction
/// flood protector.
fn buy(world: &mut World, lines: &[(i32, i64)]) {
    world.tick += 20;
    shop::handle_request_buy_item(world, 1, &buy_body(LIST, lines));
}

fn stock_of(world: &World, list_id: i32, item_id: i32) -> i64 {
    let product = world
        .data
        .buy_lists
        .get(list_id)
        .and_then(|l| l.product(item_id))
        .expect("product");
    shop::stock_left(world, list_id, product)
}

/// `BuyListTaskManager`'s product sweep (1 s, then every 60 s) after `due`.
fn restock_beat(due: u64) -> u64 {
    crate::game_loop::scheduler::next_sweep_tick(due, 10, 600)
}

fn restock_tasks(world: &World) -> Vec<ScheduledTask> {
    world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .filter(|t| matches!(t, ScheduledTask::BuyListRestock { .. }))
        .collect()
}

/// **A line with no `price` sells at the item's reference price.**
///
/// Java resolves this in `Product`'s constructor, not in the parser, so it is
/// easy to read `BuyListData.parseDocument` and conclude a bare `<item
/// id="2505" />` has no price. Thousands of the shipped lines are bare, so
/// treating -1 as "unbuyable" would empty those shelves.
#[test]
fn a_line_with_no_declared_price_sells_at_the_reference_price() {
    let (mut world, _db, _rx) = stock_world();
    let before = adena_of(&world, 3001);

    buy(&mut world, &[(FANG, 1)]);

    assert_eq!(count_of_item(&world, 3001, FANG), 1, "delivered");
    // 7000 reference price + the list's `baseTax="20"`.
    assert_eq!(
        before - adena_of(&world, 3001),
        8400,
        "reference price + 20%"
    );
}

/// **A limited product sells down to nothing, and the empty shelf disappears
/// from the window rather than showing a zero.**
#[test]
fn a_limited_product_sells_out_and_leaves_the_buy_window() {
    let (mut world, _db, mut rx) = stock_world();
    assert_eq!(stock_of(&world, LIST, SCROLL), SCROLL_STOCK);

    buy(&mut world, &[(SCROLL, SCROLL_STOCK)]);
    assert_eq!(count_of_item(&world, 3001, SCROLL), SCROLL_STOCK);
    assert_eq!(stock_of(&world, LIST, SCROLL), 0, "shelf emptied");

    // One more is refused outright — nothing delivered, nothing charged.
    let adena = adena_of(&world, 3001);
    buy(&mut world, &[(SCROLL, 1)]);
    assert_eq!(count_of_item(&world, 3001, SCROLL), SCROLL_STOCK, "no sale");
    assert_eq!(adena_of(&world, 3001), adena, "and no charge");

    // And the window drops the line entirely (`getCount() > 0 ||
    // !hasLimitedStock()`), rather than offering a 0-quantity entry.
    drain(&mut rx);
    shop::show_buy_window(&mut world, 1, 3001, NPC_OID, LIST);
    let offered = buy_tab(&drain(&mut rx)).expect("a buy tab went out");
    assert!(
        !offered.iter().any(|&(id, _)| id == SCROLL),
        "the sold-out product is not offered, got {offered:?}"
    );
    // The shield on the same list is unlimited and still there — and
    // reads as quantity 0, which is what `getCount()` returns for it.
    assert!(
        offered.contains(&(SHIELD, 0)),
        "the unlimited line is still offered, got {offered:?}"
    );
}

/// The `(item id, quantity)` pairs of the buy tab (`ExBuySellList` type 0),
/// parsed rather than scanned for — the sell tab that follows it lists what
/// the player is holding, so a byte scan finds the item either way.
fn buy_tab(packets: &[Vec<u8>]) -> Option<Vec<(i32, i64)>> {
    /// mask, oid, id, T1, count, type2, ct1, equipped, bodypart, enchant,
    /// ct2, mana, time, available, the two protocol-140 bytes, price.
    const PRODUCT_LEN: usize = 1 + 4 + 4 + 1 + 8 + 1 + 1 + 2 + 8 + 1 + 1 + 4 + 4 + 1 + 2 + 8;
    /// 0xFE, 0x00B8, type, money, list id, slots, entry count.
    const HEADER_LEN: usize = 1 + 2 + 4 + 8 + 4 + 4 + 2;
    let i32_at = |p: &[u8], o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
    let p = packets.iter().find(|p| {
        p.len() >= HEADER_LEN
            && p[0] == 0xFE
            && i16::from_le_bytes([p[1], p[2]]) == network::trade::EX_BUY_SELL_LIST
            && i32_at(p, 3) == 0
    })?;
    let n = i16::from_le_bytes([p[HEADER_LEN - 2], p[HEADER_LEN - 1]]) as usize;
    assert_eq!(
        p.len(),
        HEADER_LEN + n * PRODUCT_LEN,
        "the declared entry count must match the bytes actually written — \
         Java's own BuyList packet fails this when a product is sold out"
    );
    Some(
        (0..n)
            .map(|i| {
                let at = HEADER_LEN + i * PRODUCT_LEN;
                (
                    i32_at(p, at + 5),
                    i64::from_le_bytes(p[at + 10..at + 18].try_into().unwrap()),
                )
            })
            .collect(),
    )
}

/// **The shelf refills after `restock_delay`.**
#[test]
fn stock_comes_back_after_the_restock_delay() {
    let (mut world, _db, _rx) = stock_world();
    buy(&mut world, &[(SCROLL, 2)]);
    assert_eq!(stock_of(&world, LIST, SCROLL), 3);

    // The first 60 s sweep beat after the deadline.
    let at = restock_beat(world.tick + RESTOCK_TICKS);
    let wait = at - world.tick - 1;
    advance_ticks(&mut world, wait);
    assert_eq!(stock_of(&world, LIST, SCROLL), 3, "not yet");

    advance_ticks(&mut world, 1);
    assert_eq!(
        stock_of(&world, LIST, SCROLL),
        SCROLL_STOCK,
        "back to a full shelf"
    );
    assert!(restock_tasks(&world).is_empty(), "and the timer is spent");
}

/// **The restock clock starts at the first sale since the last restock, not
/// at the most recent one.**
///
/// `BuyListTaskManager.add` is a `containsKey` no-op, so a shop that is bought
/// from steadily still restocks on schedule. Pushing the deadline forward on
/// each sale — the reasonable-looking alternative — would let a busy merchant
/// stay empty forever.
#[test]
fn the_restock_clock_starts_at_the_first_sale_not_the_last() {
    let (mut world, _db, _rx) = stock_world();
    buy(&mut world, &[(SCROLL, 1)]);
    let at = restock_beat(world.tick + RESTOCK_TICKS);

    // Half the delay later, buy again.
    advance_ticks(&mut world, RESTOCK_TICKS / 2);
    buy(&mut world, &[(SCROLL, 1)]);
    assert_eq!(stock_of(&world, LIST, SCROLL), 3);
    assert_eq!(
        restock_tasks(&world).len(),
        1,
        "the second sale did not arm a second timer"
    );

    // The remaining half of the *original* delay is enough.
    let wait = at - world.tick;
    advance_ticks(&mut world, wait);
    assert_eq!(
        stock_of(&world, LIST, SCROLL),
        SCROLL_STOCK,
        "restocked on the first sale's clock"
    );
}

/// **A shelf that was part-sold before the shutdown comes back part-sold, and
/// resumes the remainder of its delay.**
#[test]
fn boot_restores_saved_stock_and_resumes_its_timer() {
    let (mut world, _db, _rx) = stock_world();
    let now = world.now_millis();
    handle_db_event(
        &mut world,
        DbEvent::BuyListStockLoaded {
            // Two left, restocking in half an hour.
            rows: vec![(LIST, SCROLL, 2, now + 30 * 60_000)],
        },
    );
    assert_eq!(stock_of(&world, LIST, SCROLL), 2, "restored");

    let at = restock_beat(world.tick + RESTOCK_TICKS / 2);
    let wait = at - world.tick - 1;
    advance_ticks(&mut world, wait);
    assert_eq!(stock_of(&world, LIST, SCROLL), 2, "not yet");
    advance_ticks(&mut world, 1);
    assert_eq!(stock_of(&world, LIST, SCROLL), SCROLL_STOCK);
}

/// **Saved rows that leave a full shelf and no timer behind at boot.**
///
/// A deadline that expired while the server was down restocks at once instead
/// of waiting out a fresh delay (`restartRestockTask`'s `else`). A row whose
/// product the datapack no longer declares is dropped, not resurrected as a
/// phantom shelf: Java warns and `continue`s; the port does the lookup on the
/// game thread, where the lists are. A row already at full stock is skipped,
/// which is also what drops a stale deadline: a full product has no timer.
#[test]
fn boot_drops_or_restocks_rows_that_need_no_timer() {
    // Label, list, item, count saved, deadline from now.
    let rows = [
        ("the deadline passed", LIST, SCROLL, 1, -1),
        ("no such product", LIST, 999_999, 1, 60_000),
        ("no such list", 999_999, SCROLL, 1, 60_000),
        ("an unlimited product", LIST, SHIELD, 1, 60_000),
        ("already full", LIST, SCROLL, SCROLL_STOCK, 60_000),
    ];
    for (label, list, item, count, deadline) in rows {
        let (mut world, _db, _rx) = stock_world();
        let at = world.now_millis() + deadline;
        handle_db_event(
            &mut world,
            DbEvent::BuyListStockLoaded {
                rows: vec![(list, item, count, at)],
            },
        );
        assert!(world.buy_list_stock.is_empty(), "{label}");
        assert!(restock_tasks(&world).is_empty(), "{label}: a timer");
        assert_eq!(stock_of(&world, LIST, SCROLL), SCROLL_STOCK, "{label}");
    }
}

/// **`RateSiegeGuardsPrice` scales a `CASTLE_GUARD` item's price, and only
/// that item's.**
///
/// The rate ships as 1, so nothing notices by default; the multiply is
/// carried because it is the one knob between a server that raises it and a
/// garrison that costs nothing. Asserted at a rate of 3 so the arithmetic is
/// actually exercised rather than confirmed to be an identity.
#[test]
fn the_siege_guard_rate_scales_only_castle_guard_items() {
    let (mut world, _db, _rx) = stock_world();
    world.cfg.rates.rate_siege_guards_price = 3.0;
    let before = adena_of(&world, 3001);

    buy(&mut world, &[(TICKET, 1)]);
    assert_eq!(count_of_item(&world, 3001, TICKET), 1);
    assert_eq!(
        before - adena_of(&world, 3001),
        180_000,
        "50 000 × 3, plus the list's 20% baseTax"
    );

    // A plain item on the same list is untouched by the rate.
    let before = adena_of(&world, 3001);
    buy(&mut world, &[(FANG, 1)]);
    assert_eq!(
        before - adena_of(&world, 3001),
        8400,
        "still 7000 + 20% — not a CASTLE_GUARD item"
    );
}

/// `ItemInfo(Product)`: the custom types are the template's type1/type2, the
/// mana -1 and the time -9999.
#[test]
fn a_buy_list_row_writes_the_product_item_info() {
    let (mut world, ..) = test_world();
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: 91730,
            kind: data::item_data::kinds::ItemKind::Etc,
            type1: 4,
            type2: 5,
            ..Default::default()
        });
    let list = data::buy_list_data::BuyList {
        list_id: 1,
        npcs: vec![],
        products: vec![data::buy_list_data::Product::unlimited(91730, 100, 0)],
    };
    let inv = data::model::inventory::Inventory::new();
    let p = network::trade::buy_list(&list, &inv, &world.data, 0.0, 1.0, |_| 0);
    // ex opcode (1 + 2), type 4, adena 8, list id 4, slots 4, count 2.
    let row = 3 + 4 + 8 + 4 + 4 + 2;
    // mask 1, oid 4, item id 4, T1 1, count 8 → type2 at +18.
    assert_eq!(p[row + 18], 5, "type2");
    assert_eq!(p[row + 19], 4, "custom type 1 = template type1");
    // equipped 2, body part 8, enchant 1 → custom type 2 at +31.
    assert_eq!(p[row + 31], 5, "custom type 2 = template type2");
    let i32_at = |o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
    assert_eq!(i32_at(row + 32), -1, "mana");
    assert_eq!(i32_at(row + 36), -9999, "time");
}

/// `ItemsAutoDestroyTaskManager` (5 s) and `BuyListTaskManager` (1 s first,
/// then 60 s): a deadline is met at the first sweep after it.
#[test]
fn sweeps_meet_a_deadline_on_their_beat() {
    use crate::game_loop::scheduler::next_sweep_tick;
    assert_eq!(next_sweep_tick(0, 50, 50), 50);
    assert_eq!(next_sweep_tick(49, 50, 50), 50);
    assert_eq!(next_sweep_tick(50, 50, 50), 100);
    assert_eq!(next_sweep_tick(5, 10, 600), 10);
    assert_eq!(next_sweep_tick(11, 10, 600), 610);
}
