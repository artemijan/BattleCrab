//! Player-to-player commerce: private sell and buy stores, package stores,
//! direct trade, and the shop bypass.

use super::*;

/// A heal on another player: Heal.java's `power + sqrt(2·mAtk)` amount,
/// overheal-clamped, SM 1067 to the healed target.
#[test]
fn heal_on_other_restores_hp_with_formula() {
    let (mut world, ..) = cast_test_world();
    let mut _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&3002)
        .unwrap()
        .cur_hp = 50.0;
    handle_action(&mut world, 1, &action_body(3002, 0));
    drain(&mut b_rx);

    // TARGET-type skills need no ctrl.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(world.objects.has_component::<Casting>(&3001));
    drain(&mut b_rx); // ExRotation + MagicSkillUse

    advance_ticks(&mut world, 10); // hit 500 ms + cancel 500 ms

    let heal = 83.0
        + formulas::heal::calc_heal(
            pcs(&world, 3001).m_atk,
            false,
            false,
            0,
            formulas::heal::HealCaster::PlayerMage,
            1.0,
            1.0,
        );
    assert!(
        heal > 50.0,
        "sanity: heal ({heal}) overflows the missing 50 HP"
    );
    assert_eq!(
        pvit(&world, 3002).cur_hp,
        100.0,
        "overheal clamped at max HP"
    );
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::MAGIC_SKILL_LAUNCHED
    );
    assert_eq!(
        sm_id(&b_rx.try_recv().unwrap()),
        server_packets::sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1
    );
    assert_eq!(
        b_rx.try_recv().unwrap()[0],
        server_packets::opcodes::STATUS_UPDATE
    );
}

/// The `Buy <listId>` bypass opens the buy window: the BUY tab (type 0,
/// list id + adena + both products), the SELL tab (type 1) and the castle
/// tax tab (type 3), as `Merchant.showBuyWindow` sends them.
#[test]
fn buy_bypass_opens_buy_and_sell_tabs() {
    let (mut world, _db_rx, mut rx) = shop_world();
    handle_request_bypass_to_server(&mut world, 1, &bypass_body(&format!("npc_{NPC_OID}_Buy 3")));
    let pkts = drain(&mut rx);
    let tabs: Vec<_> = pkts
        .iter()
        .filter(|p| is_ex(p, crate::network::trade::EX_BUY_SELL_LIST))
        .collect();
    assert_eq!(tabs.len(), 3, "buy, sell and tax tabs");
    // BUY tab: type 0, money 1000, list id 3, then the product table.
    let buy = tabs[0];
    assert_eq!(i32::from_le_bytes(buy[3..7].try_into().unwrap()), 0);
    assert_eq!(i64::from_le_bytes(buy[7..15].try_into().unwrap()), 1000);
    assert_eq!(i32::from_le_bytes(buy[15..19].try_into().unwrap()), 3);
    // SELL tab leads with type 1.
    assert_eq!(i32::from_le_bytes(tabs[1][3..7].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(tabs[2][3..7].try_into().unwrap()), 3);

    // A non-merchant NPC refuses the same bypass.
    add_test_npc(&mut world, NPC_OID + 1, 30002, "Folk", 5, 120, 0, 0);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{}_Buy 3", NPC_OID + 1)),
    );
    let pkts = drain(&mut rx);
    assert!(
        !pkts
            .iter()
            .any(|p| is_ex(p, crate::network::trade::EX_BUY_SELL_LIST))
    );
}

/// A private sell store: the owner sets a list (store activates + store byte),
/// and a buyer purchases — items move seller→buyer, adena buyer→seller.
#[test]
fn private_store_sell_and_buy() {
    use crate::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut seller_rx = ingame_player_access(&mut world, 1, 9600, 0);
    let mut buyer_rx = ingame_player_access(&mut world, 2, 9601, 0);
    drain(&mut seller_rx);
    drain(&mut buyer_rx);
    // Seller has 10 Crystal (D); buyer has 1000 adena.
    inventory::add_inventory_item(&mut world, 9600, 1458, 10).unwrap();
    inventory::add_inventory_item(&mut world, 9601, 57, 1000).unwrap();
    let crystal_oid = item_oid(&world, 9600, 1458);

    // Seller sets the store: sell 4 crystals at 100 adena each.
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_SELL);
    w.write_i32(0); // not package
    w.write_i32(1); // one line
    w.write_i32(crystal_oid);
    w.write_i64(4);
    w.write_i64(100);
    w.write_string(""); // unknown
    on_packet(&mut world, 1, w.into_bytes());
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9600)
            .unwrap()
            .store_type,
        1,
        "store active"
    );
    assert_eq!(
        world
            .objects
            .get_component::<model::components::commerce::PrivateStore>(&9600)
            .unwrap()
            .items
            .len(),
        1
    );

    // Buyer buys all 4.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
    w.write_i32(9600); // seller
    w.write_i32(1);
    w.write_i32(crystal_oid);
    w.write_i64(4);
    w.write_i64(100);
    drain(&mut seller_rx);
    on_packet(&mut world, 2, w.into_bytes());

    // `TradeList.privateStoreBuy`'s messages: crystals stack, so the counted
    // pair; and the owner's `ExPrivateStoreSellingResult` (0xFE:0x1C9).
    let to_seller = drain(&mut seller_rx);
    assert!(has_sm(
        &to_seller,
        server_packets::sm_ids::C1_PURCHASED_S3_S2_S
    ));
    assert!(has_sm(
        &drain(&mut buyer_rx),
        server_packets::sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1
    ));
    let result = to_seller
        .iter()
        .find(|p| p[0] == 0xFE && p[1..3] == [0xC9, 0x01])
        .expect("the selling result");
    assert_eq!(
        i32::from_le_bytes(result[3..7].try_into().unwrap()),
        crystal_oid
    );
    assert_eq!(i64::from_le_bytes(result[7..15].try_into().unwrap()), 4);

    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9601)
            .unwrap()
            .count_of(1458),
        4,
        "buyer got 4 crystals"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9601)
            .unwrap()
            .count_of(57),
        600,
        "buyer paid 400"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9600)
            .unwrap()
            .count_of(1458),
        6,
        "seller has 6 left"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9600)
            .unwrap()
            .count_of(57),
        400,
        "seller earned 400"
    );
    // Store emptied of its offered stock → closed.
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9600)
            .unwrap()
            .store_type,
        0,
        "store closed when sold out"
    );
}

/// A full player-to-player trade: request → accept → both add items → both
/// confirm → the offered items swap.
#[test]
fn player_trade_swaps_items() {
    use crate::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);
    inventory::add_inventory_item(&mut world, 9700, 1458, 10).unwrap(); // A: Crystal D
    inventory::add_inventory_item(&mut world, 9701, 1459, 10).unwrap(); // B: Crystal C
    let a_oid = item_oid(&world, 9700, 1458);
    let b_oid = item_oid(&world, 9701, 1459);
    let one_int = |op: u8, v: i32| {
        let mut w = PacketWriter::new();
        w.write_u8(op);
        w.write_i32(v);
        w.into_bytes()
    };
    let add = |oid: i32, n: i64| {
        let mut w = PacketWriter::new();
        w.write_u8(cop::ADD_TRADE_ITEM);
        w.write_i32(0);
        w.write_i32(oid);
        w.write_i64(n);
        w.into_bytes()
    };

    // A requests, B accepts → both in a trade.
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, 9701));
    assert_eq!(
        world
            .objects
            .get_component::<model::components::commerce::PendingTrade>(&9701)
            .map(|p| p.from),
        Some(9700)
    );
    on_packet(&mut world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    assert_eq!(
        world
            .objects
            .get_component::<model::components::commerce::Trade>(&9700)
            .unwrap()
            .partner,
        9701
    );

    // A offers 4 Crystal D, B offers 3 Crystal C.
    on_packet(&mut world, 1, add(a_oid, 4));
    on_packet(&mut world, 2, add(b_oid, 3));
    assert_eq!(
        world
            .objects
            .get_component::<model::components::commerce::Trade>(&9700)
            .unwrap()
            .items[0]
            .count,
        4
    );

    // Both confirm → swap.
    on_packet(&mut world, 1, one_int(cop::TRADE_DONE, 1));
    on_packet(&mut world, 2, one_int(cop::TRADE_DONE, 1));

    let a_inv = |w: &World, id: i32| {
        w.objects
            .get_component::<Inventory>(&9700)
            .unwrap()
            .count_of(id)
    };
    let b_inv = |w: &World, id: i32| {
        w.objects
            .get_component::<Inventory>(&9701)
            .unwrap()
            .count_of(id)
    };
    assert_eq!(
        (a_inv(&world, 1458), a_inv(&world, 1459)),
        (6, 3),
        "A: -4 D, +3 C"
    );
    assert_eq!(
        (b_inv(&world, 1458), b_inv(&world, 1459)),
        (4, 7),
        "B: +4 D, -3 C"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::Trade>(&9700),
        "trade closed"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::Trade>(&9701),
        "trade closed"
    );
}

/// `TradeList.addItem` refuses a count above what the bag holds and a second
/// offer of the same item, and an accepted offer echoes `TradeOwnAdd`,
/// `TradeUpdate` (what is left in the bag) and `TradeOtherAdd` in both phases.
#[test]
fn trade_offers_follow_java_add_rules() {
    use commons::network::PacketReader;

    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    inventory::add_inventory_item(&mut world, 9700, 1458, 10).unwrap(); // Crystal D
    let crystal = item_oid(&world, 9700, 1458);
    let one_int = |op: u8, v: i32| {
        let mut w = PacketWriter::new();
        w.write_u8(op);
        w.write_i32(v);
        w.into_bytes()
    };
    let add = |oid: i32, n: i64| {
        let mut w = PacketWriter::new();
        w.write_u8(cop::ADD_TRADE_ITEM);
        w.write_i32(0);
        w.write_i32(oid);
        w.write_i64(n);
        w.into_bytes()
    };
    let offered = |world: &World| {
        world
            .objects
            .get_component::<model::components::commerce::Trade>(&9700)
            .unwrap()
            .items
            .iter()
            .map(|s| s.count)
            .collect::<Vec<_>>()
    };
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, 9701));
    on_packet(&mut world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    let opened = drain(&mut a_rx);
    let starts: Vec<_> = opened
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::TRADE_START)
        .collect();
    assert_eq!(starts.len(), 2, "TradeStart goes out in both phases");
    assert_eq!((starts[0][1], starts[1][1]), (1, 2));
    drain(&mut b_rx);

    on_packet(&mut world, 1, add(crystal, 11));
    assert!(offered(&world).is_empty(), "more than the bag holds");

    on_packet(&mut world, 1, add(crystal, 4));
    assert_eq!(offered(&world), [4]);
    let out = drain(&mut a_rx);
    let update = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::TRADE_UPDATE && p[1] == 2)
        .expect("TradeUpdate phase 2");
    let mut r = PacketReader::new(&update[2..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i16(), Some(3), "a stack with some left is modified");
    r.read_bytes(2 + 4 + 4 + 1);
    assert_eq!(r.read_i64(), Some(6), "what is left in the bag");
    assert_eq!(
        out.iter()
            .filter(|p| p[0] == server_packets::opcodes::TRADE_OWN_ADD)
            .count(),
        2
    );
    assert_eq!(
        drain(&mut b_rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::TRADE_OTHER_ADD)
            .count(),
        2
    );

    on_packet(&mut world, 1, add(crystal, 2));
    assert_eq!(
        offered(&world),
        [4],
        "an item already offered stays as it was"
    );
}

/// Build a `SetPrivateStoreListBuy` body: the wanted lines, keyed by item id
/// with the client's enchant/augment/element tail and empty ensoul arrays.
fn set_buy_list(lines: &[(i32, i64, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_BUY);
    w.write_i32(lines.len() as i32);
    for &(item_id, count, price) in lines {
        w.write_i32(item_id);
        w.write_i16(0); // enchant
        w.write_i16(0); // unknown
        w.write_i64(count);
        w.write_i64(price);
        w.write_i32(0); // augment option 1
        w.write_i32(0); // augment option 2
        w.write_i32(0); // augment option 3
        for _ in 0..8 {
            w.write_i16(0); // attack element + six defences
        }
        w.write_i32(0); // visual id
        w.write_u8(0); // soul-crystal options
        w.write_u8(0); // special soul-crystal options
        for _ in 0..5 {
            w.write_u8(0); // unknown
        }
        w.write_string(""); // unknown
    }
    w.into_bytes()
}

/// Build a `RequestPrivateStoreSell` body: the store owner and the offered
/// lines, with the soul-crystal/SA tails empty.
fn store_sell_body(store_player: i32, lines: &[(i32, i32, i64, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_SELL);
    w.write_i32(store_player);
    w.write_i32(lines.len() as i32);
    for &(object_id, item_id, count, price) in lines {
        w.write_i32(object_id);
        w.write_i32(item_id);
        w.write_i16(0); // enchant
        w.write_i16(0); // unknown
        w.write_i64(count);
        w.write_i64(price);
        w.write_i32(0); // visual
        w.write_i32(0); // option 1
        w.write_i32(0); // option 2
        w.write_u8(0); // soul-crystal options
        w.write_u8(0); // SA effects
    }
    w.into_bytes()
}

/// A private **buy** store: the owner posts what they want, a customer sells
/// into it — items customer→owner, adena owner→customer.
#[test]
fn private_buy_store_takes_items_and_pays_out() {
    use crate::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut owner_rx = ingame_player_access(&mut world, 1, 9610, 0);
    let mut seller_rx = ingame_player_access(&mut world, 2, 9611, 0);
    drain(&mut owner_rx);
    drain(&mut seller_rx);
    // The buyer has 1000 adena to spend; the seller has 10 D-grade crystals.
    inventory::add_inventory_item(&mut world, 9610, 57, 1000).unwrap();
    inventory::add_inventory_item(&mut world, 9611, 1458, 10).unwrap();
    let crystal_oid = item_oid(&world, 9611, 1458);

    // Wanted: 4 crystals at 100 adena each (400 total, affordable).
    on_packet(&mut world, 1, set_buy_list(&[(1458, 4, 100)]));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9610)
            .unwrap()
            .store_type,
        3,
        "the buy store is open"
    );

    // The customer offers ten, but only four are wanted — the rest stay put.
    drain(&mut owner_rx);
    drain(&mut seller_rx);
    on_packet(
        &mut world,
        2,
        store_sell_body(9610, &[(crystal_oid, 1458, 10, 100)]),
    );
    // `TradeList.privateStoreSell`: the owner bought, so the messages swap
    // sides, and the owner hears `ExPrivateStoreBuyingResult` (0xFE:0x1C8).
    let to_owner = drain(&mut owner_rx);
    assert!(has_sm(
        &to_owner,
        server_packets::sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1
    ));
    assert!(has_sm(
        &drain(&mut seller_rx),
        server_packets::sm_ids::C1_PURCHASED_S3_S2_S
    ));
    let result = to_owner
        .iter()
        .find(|p| p[0] == 0xFE && p[1..3] == [0xC8, 0x01])
        .expect("the buying result");
    assert_eq!(i64::from_le_bytes(result[7..15].try_into().unwrap()), 4);
    {
        let seller_inv = world.objects.get_component::<Inventory>(&9611).unwrap();
        assert_eq!(
            seller_inv.count_of(1458),
            6,
            "only the four wanted changed hands"
        );
        assert_eq!(
            seller_inv.count_of(57),
            400,
            "and were paid for at 100 each"
        );
    }
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9610)
            .unwrap()
            .store_type,
        0,
        "a filled buy store closes"
    );

    // Re-open a smaller store and fill it in two goes.
    on_packet(&mut world, 1, set_buy_list(&[(1458, 4, 100)]));
    on_packet(
        &mut world,
        2,
        store_sell_body(9610, &[(crystal_oid, 1458, 3, 100)]),
    );
    let seller_inv = world.objects.get_component::<Inventory>(&9611).unwrap();
    assert_eq!(
        seller_inv.count_of(1458),
        3,
        "three more crystals handed over"
    );
    assert_eq!(seller_inv.count_of(57), 700, "paid 300 more adena");
    let owner_inv = world.objects.get_component::<Inventory>(&9610).unwrap();
    assert_eq!(owner_inv.count_of(1458), 7, "the owner received them");
    assert_eq!(owner_inv.count_of(57), 300, "and spent 300 more");
    // One line still wanted, so the store stays open.
    assert_eq!(
        world
            .objects
            .get_component::<model::components::commerce::PrivateBuyStore>(&9610)
            .unwrap()
            .items[0]
            .count,
        1,
        "one crystal still wanted"
    );

    // Filling the last one closes the store.
    on_packet(
        &mut world,
        2,
        store_sell_body(9610, &[(crystal_oid, 1458, 1, 100)]),
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9610)
            .unwrap()
            .store_type,
        0,
        "a filled buy store closes"
    );
}

/// A buy store may not ask for more than the owner can pay for.
#[test]
fn private_buy_store_refuses_an_unaffordable_list() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9612, 0);
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, 9612, 57, 100).unwrap();

    // 10 × 100 = 1000 adena wanted, but only 100 in the purse.
    on_packet(&mut world, 1, set_buy_list(&[(1458, 10, 100)]));

    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9612)
            .unwrap()
            .store_type,
        0,
        "the store never opened"
    );
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::THE_PURCHASE_PRICE_IS_HIGHER_THAN_YOUR_MONEY
        ),
        "and the client is told why"
    );
}

/// The wanted list is capped by `MaxPvtStoreBuySlots*` (4 for a non-Dwarf).
#[test]
fn private_buy_store_enforces_the_slot_limit() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9613, 0);
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, 9613, 57, 1_000_000).unwrap();

    let five = [
        (1458, 1, 100),
        (1459, 1, 100),
        (1460, 1, 100),
        (1461, 1, 100),
        (1462, 1, 100),
    ];
    on_packet(&mut world, 1, set_buy_list(&five));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9613)
            .unwrap()
            .store_type,
        0,
        "five lines is one over the limit"
    );

    on_packet(&mut world, 1, set_buy_list(&five[..4]));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9613)
            .unwrap()
            .store_type,
        3,
        "four lines is fine"
    );
}

/// **A package store sells its whole list as one lot.** `/packagesale` (player
/// action 61) opens the manage window in package mode; the store then reports
/// `PACKAGE_SELL` (8), and a buyer who asks for fewer lines than it holds is
/// refused outright — Java's anti-bot check. Taking every line goes through.
#[test]
fn package_store_is_all_or_nothing() {
    use crate::model::components::commerce::PrivateStore;
    use crate::model::inventory::Inventory;

    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4300_0000..0x4300_0200;
    let mut seller_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let mut buyer_rx = ingame_player_access(&mut world, 2, 9701, 0);
    // Two distinct items so the package has two lines.
    inventory::add_inventory_item(&mut world, 9700, 1458, 5).unwrap(); // Crystal (D)
    inventory::add_inventory_item(&mut world, 9700, 1459, 5).unwrap(); // Crystal (C)
    inventory::add_inventory_item(&mut world, 9701, 57, 10_000).unwrap();
    let (a, b) = (item_oid(&world, 9700, 1458), item_oid(&world, 9700, 1459));
    drain(&mut seller_rx);
    drain(&mut buyer_rx);

    // `/packagesale` → the manage window opens with the package flag set.
    // The press dispatches through `ActionData.xml`'s handler table, which the
    // fixture world ships empty: without the row the packet finds no handler
    // and no window opens at all.
    world
        .data
        .action_data
        .insert_row_for_test(61, "PrivateStore", 8);
    let mut act = PacketWriter::new();
    act.write_u8(cop::REQUEST_ACTION_USE);
    act.write_i32(61);
    act.write_i32(0);
    act.write_u8(0);
    on_packet(&mut world, 1, act.into_bytes());
    let manage = drain(&mut seller_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_MANAGE_LIST)
        .expect("the manage window");
    assert_eq!(manage[1], 1, "the header phase comes first");
    assert_eq!(
        i32::from_le_bytes([manage[6], manage[7], manage[8], manage[9]]),
        1,
        "the window is flagged as a package sale"
    );

    // Open the package store with both lines.
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_SELL);
    w.write_i32(1); // package sale
    w.write_i32(2);
    w.write_i32(a);
    w.write_i64(5);
    w.write_i64(100);
    w.write_string("");
    w.write_i32(b);
    w.write_i64(5);
    w.write_i64(200);
    w.write_string("");
    on_packet(&mut world, 1, w.into_bytes());
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9700)
            .unwrap()
            .store_type,
        8,
        "PACKAGE_SELL"
    );
    assert!(
        world
            .objects
            .get_component::<PrivateStore>(&9700)
            .unwrap()
            .packaged
    );

    // Buying only one of the two lines is refused — nothing moves.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
    w.write_i32(9700);
    w.write_i32(1);
    w.write_i32(a);
    w.write_i64(5);
    w.write_i64(100);
    on_packet(&mut world, 2, w.into_bytes());
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9701)
            .unwrap()
            .count_of(57),
        10_000,
        "a partial package purchase pays nothing"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9701)
            .unwrap()
            .count_of(1458),
        0,
        "…and delivers nothing"
    );

    // Taking the whole package works: 5×100 + 5×200 = 1500 adena.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
    w.write_i32(9700);
    w.write_i32(2);
    w.write_i32(a);
    w.write_i64(5);
    w.write_i64(100);
    w.write_i32(b);
    w.write_i64(5);
    w.write_i64(200);
    on_packet(&mut world, 2, w.into_bytes());

    let buyer = world.objects.get_component::<Inventory>(&9701).unwrap();
    assert_eq!(buyer.count_of(1458), 5, "first line delivered");
    assert_eq!(buyer.count_of(1459), 5, "second line delivered");
    assert_eq!(
        buyer.count_of(57),
        10_000 - 1_500,
        "and paid for as one lot"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&9700)
            .unwrap()
            .store_type,
        0,
        "the emptied store closes"
    );
}

/// **`SetPrivateStoreWholeMsg` (ex 0x47) titles the package store** and echoes
/// `ExPrivateStoreSetWholeMsg` back — the package-sell counterpart of
/// `PrivateStoreMsgSell`, which was missing entirely.
#[test]
fn package_store_title_round_trips() {
    use crate::model::components::commerce::PrivateStore;

    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 9702, 0);
    drain(&mut rx);

    let mut body = PacketWriter::new();
    body.write_string("Whole lot!");
    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::SET_PRIVATE_STORE_WHOLE_MSG,
            &body.into_bytes(),
        ),
    );

    assert_eq!(
        world
            .objects
            .get_component::<PrivateStore>(&9702)
            .map(|s| s.title.clone()),
        Some("Whole lot!".to_string())
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PRIVATE_STORE_WHOLE_MSG)),
        "the title is echoed back"
    );
}

/// **Opening a shop suppresses inventory refreshes for 1500 ms** (Java
/// `Player.setInventoryBlockingStatus` + `InventoryEnableTask`).
///
/// The client fires its own `RequestItemList` while a buy window is coming up;
/// answering it redraws the inventory over the window the player just asked
/// for. Java ignores those requests for 1.5 s, and so does this now.
#[test]
fn a_shop_window_suppresses_item_list_refreshes_briefly() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    // Not blocked to begin with: a plain request is answered.
    drain(&mut rx);
    items::handle_request_item_list(&mut world, 1);
    assert!(
        !drain(&mut rx).is_empty(),
        "an unblocked item-list request is answered"
    );

    // Block, as opening a shop/warehouse does.
    inventory::block_inventory(&mut world, 3001);
    items::handle_request_item_list(&mut world, 1);
    assert!(
        drain(&mut rx).is_empty(),
        "the request is dropped while the window is opening"
    );

    // 1500 ms later the scheduled task lifts it. Java's task clears the flag
    // unconditionally, so a second window opened inside the window is
    // unblocked by the *first* task rather than extending the block.
    advance_ticks(&mut world, 16); // 1.6 s at 10 ticks/s
    assert!(
        !world.inventory_blocked.contains(&3001),
        "InventoryEnableTask lifted the block"
    );
    items::handle_request_item_list(&mut world, 1);
    assert!(
        !drain(&mut rx).is_empty(),
        "refreshes are answered again once the window has settled"
    );
}

/// **The buy-store setup window is two-phase, and its reference list is
/// Java's `getUniqueItems(false, true, true)`.** Phase 1 carries the owner and
/// adena behind a hard 0 count; phase 2 lists one line per item id, leaving
/// out adena and anything equipped — but a spare copy of an equipped item
/// still shows.
#[test]
fn buy_manage_window_lists_unique_available_items() {
    use crate::model::inventory::Inventory;
    use commons::network::PacketReader;

    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4400_0000..0x4400_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9800, 0);
    inventory::add_inventory_item(&mut world, 9800, 57, 1_000).unwrap();
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&9800).unwrap();
        inv.add_item(&data.item_data, 9801, 1, 1); // Short Sword, equipped below
        inv.add_item(&data.item_data, 9802, 1, 1); // its spare
        inv.add_item(&data.item_data, 9803, 1458, 5); // Crystal (D)
    }
    items::handle_use_item(&mut world, 1, &use_item_body(9801));
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_MANAGE_BUY);
    on_packet(&mut world, 1, w.into_bytes());
    let windows: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_BUY_MANAGE_LIST)
        .collect();
    assert_eq!(windows.len(), 2, "header then items");

    let mut r = PacketReader::new(&windows[0][1..]);
    assert_eq!(r.read_u8().unwrap(), 1);
    assert_eq!(r.read_i32().unwrap(), 9800);
    assert_eq!(r.read_i64().unwrap(), 1_000);
    assert_eq!(r.read_i32().unwrap(), 0, "phase 1 hides the list");

    let mut r = PacketReader::new(&windows[1][1..]);
    assert_eq!(r.read_u8().unwrap(), 2);
    assert_eq!(r.read_i32().unwrap(), 2, "spare sword + crystals");
    assert_eq!(r.read_i32().unwrap(), 2);
    r.read_i16().unwrap(); // mask
    let first_oid = r.read_i32().unwrap();
    assert!(
        first_oid == 9802 || first_oid == 9803,
        "neither adena nor the worn sword lead the list (got {first_oid})"
    );
}

/// Two players with a trade open, A offering `a_item` x `a_n` (and B offering
/// nothing). Returns the world, both receivers and A's item object id.
fn open_trade(
    a_item: i32,
    a_n: i64,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    i32,
) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    inventory::add_inventory_item(&mut world, 9700, a_item, a_n).unwrap();
    let a_oid = item_oid(&world, 9700, a_item);
    let one_int = |op: u8, v: i32| {
        let mut w = PacketWriter::new();
        w.write_u8(op);
        w.write_i32(v);
        w.into_bytes()
    };
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, 9701));
    on_packet(&mut world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    drain(&mut a_rx);
    drain(&mut b_rx);
    (world, a_rx, b_rx, a_oid)
}

fn trade_packet(op: u8, fields: &[i64]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(op);
    match fields {
        [oid, n] => {
            w.write_i32(0);
            w.write_i32(*oid as i32);
            w.write_i64(*n);
        }
        [v] => w.write_i32(*v as i32),
        _ => {}
    }
    w.into_bytes()
}

/// `TradeList.doExchange`: a finished trade says "Your trade was successful.",
/// and `onTradeConfirm` tells the other side who confirmed first.
#[test]
fn a_finished_trade_says_so_and_a_confirm_names_the_confirmer() {
    let (mut world, mut a_rx, mut b_rx, a_oid) = open_trade(1458, 10);
    on_packet(
        &mut world,
        1,
        trade_packet(cop::ADD_TRADE_ITEM, &[a_oid.into(), 4]),
    );
    drain(&mut b_rx);

    on_packet(&mut world, 1, trade_packet(cop::TRADE_DONE, &[1]));
    assert!(
        has_sm(
            &drain(&mut b_rx),
            server_packets::sm_ids::C1_HAS_CONFIRMED_THE_TRADE
        ),
        "the partner is told who confirmed"
    );

    // The offer is frozen once confirmed.
    on_packet(
        &mut world,
        1,
        trade_packet(cop::ADD_TRADE_ITEM, &[a_oid.into(), 5]),
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_MAY_NO_LONGER_ADJUST_ITEMS_IN_THE_TRADE_BECAUSE_THE_TRADE_HAS_BEEN_CONFIRMED
    ));

    on_packet(&mut world, 2, trade_packet(cop::TRADE_DONE, &[1]));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOUR_TRADE_WAS_SUCCESSFUL
    ));
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOUR_TRADE_WAS_SUCCESSFUL
    ));
    assert_eq!(inventory::count_of(&world, 9701, 1458), 4);
}

/// `doExchange`'s weight gate: items that would push the receiver past their
/// load move nothing and both sides are told.
#[test]
fn a_trade_past_the_receivers_weight_moves_nothing() {
    let (mut world, mut a_rx, mut b_rx, a_oid) = open_trade(1060, 10);
    on_packet(
        &mut world,
        1,
        trade_packet(cop::ADD_TRADE_ITEM, &[a_oid.into(), 10]),
    );
    // Nobody can carry anything.
    world.cfg.character.alt_weight_limit = 0.0001;
    drain(&mut a_rx);
    drain(&mut b_rx);

    on_packet(&mut world, 1, trade_packet(cop::TRADE_DONE, &[1]));
    on_packet(&mut world, 2, trade_packet(cop::TRADE_DONE, &[1]));

    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::WEIGHT_LIMIT_IS_EXCEEDED
    ));
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::WEIGHT_LIMIT_IS_EXCEEDED
    ));
    assert_eq!(inventory::count_of(&world, 9700, 1060), 10, "nothing moved");
    assert_eq!(inventory::count_of(&world, 9701, 1060), 0);
}

/// `SendWareHouseWithDrawList`'s room checks: a withdrawal that would push the
/// bag past its load moves nothing and says "Weight limit is exceeded."
#[test]
fn a_withdrawal_past_the_weight_limit_moves_nothing() {
    use crate::game_loop::commerce::warehouse;
    use crate::model::inventory::{Inventory, Warehouse};
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
    let oid = 0x4900_0001;
    let mut wh = Inventory::new();
    wh.add_item(&world.data.item_data, oid, 1060, 10);
    world.objects.add_components(&9700, Warehouse(wh));
    world.cfg.character.alt_weight_limit = 0.0001;
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(oid);
    w.write_i64(10);
    warehouse::handle_withdraw(&mut world, 1, &w.into_bytes());

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::WEIGHT_LIMIT_IS_EXCEEDED
    ));
    assert_eq!(inventory::count_of(&world, 9700, 1060), 0);
}

/// `LimitedSayha` (71900 = one day): the first use sets the grace end time and
/// spends the item; a second use finds the time no later, says so and keeps it.
#[test]
fn a_limited_sayha_item_extends_the_grace_once() {
    use crate::model::components::player::{LIMITED_SAYHA_GRACE_ENDTIME, PlayerVariables};
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
    world
        .objects
        .add_components(&9700, PlayerVariables::default());
    inventory::add_inventory_item(&mut world, 9700, 71900, 2).unwrap();
    let oid = item_oid(&world, 9700, 71900);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(oid));
    let end = world
        .objects
        .get_component::<PlayerVariables>(&9700)
        .unwrap()
        .get_long(LIMITED_SAYHA_GRACE_ENDTIME, 0);
    assert!(
        end > commons::util::now_millis(),
        "the grace end time is set"
    );
    assert_eq!(
        inventory::count_of(&world, 9700, 71900),
        1,
        "one item spent"
    );

    advance_ticks(&mut world, 100);
    items::handle_use_item(&mut world, 1, &use_item_body(oid));
    assert_eq!(
        inventory::count_of(&world, 9700, 71900),
        1,
        "a second day does not extend a day that is still running"
    );
}

/// `UseItem`'s DECO branch: a talisman that is not worn needs an open talisman
/// slot — with none, "No equipment slot available".
#[test]
fn a_talisman_without_a_slot_says_no_slot_is_available() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
    world
        .objects
        .get_component_mut::<Player>(&9700)
        .unwrap()
        .entered_world = true;
    inventory::add_inventory_item(&mut world, 9700, 100547, 1).unwrap();
    let oid = item_oid(&world, 9700, 100547);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(oid));

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE
    ));
}

/// `UseItem`'s tail: an ensoul stone opens the ensoul window.
#[test]
fn using_an_ensoul_stone_opens_the_ensoul_window() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.ensoul = crate::data::ensoul_data::EnsoulData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
    inventory::add_inventory_item(&mut world, 9700, 90534, 1).unwrap();
    let oid = item_oid(&world, 9700, 90534);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(oid));

    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_SHOW_ENSOUL_WINDOW)),
        "the ensoul window opens"
    );
}

/// `TradeRequest`: a self-target is "incorrect", an asked player already in a
/// trade is named busy, and a request opens with "You have requested a trade".
#[test]
fn a_trade_request_answers_with_java_messages() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    let mut c_rx = ingame_player_access(&mut world, 3, 9702, 0);
    let ask = |world: &mut World, cid: u32, target: i32| {
        let mut w = PacketWriter::new();
        w.write_u8(cop::TRADE_REQUEST);
        w.write_i32(target);
        on_packet(world, cid, w.into_bytes());
    };
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain(&mut c_rx);

    ask(&mut world, 1, 9700);
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET
    ));

    ask(&mut world, 1, 9701);
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1
    ));
    // B accepts: A and B trade; C asking B is told B is busy.
    let mut w = PacketWriter::new();
    w.write_u8(cop::ANSWER_TRADE_REQUEST);
    w.write_i32(1);
    on_packet(&mut world, 2, w.into_bytes());
    drain(&mut c_rx);
    ask(&mut world, 3, 9701);
    assert!(has_sm(
        &drain(&mut c_rx),
        server_packets::sm_ids::C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER
    ));
}

/// `AnswerTradeRequest`: declining tells the requester who said no.
#[test]
fn declining_a_trade_names_the_decliner() {
    let (mut world, ..) = admin_world();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let _b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    let mut w = PacketWriter::new();
    w.write_u8(cop::TRADE_REQUEST);
    w.write_i32(9701);
    on_packet(&mut world, 1, w.into_bytes());
    drain(&mut a_rx);
    let mut w = PacketWriter::new();
    w.write_u8(cop::ANSWER_TRADE_REQUEST);
    w.write_i32(0);
    on_packet(&mut world, 2, w.into_bytes());
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE
    ));
}

/// `onTransactionRequest`: the requester is busy for `REQUEST_TIMEOUT` (15 s),
/// and an unanswered request expires on the target's side too.
#[test]
fn a_trade_request_locks_the_requester_until_it_expires() {
    let (mut world, ..) = admin_world();
    let mut a_rx = ingame_player_access(&mut world, 1, 9700, 0);
    let _b_rx = ingame_player_access(&mut world, 2, 9701, 0);
    let _c_rx = ingame_player_access(&mut world, 3, 9702, 0);
    let req = |t: i32| {
        let mut w = PacketWriter::new();
        w.write_u8(cop::TRADE_REQUEST);
        w.write_i32(t);
        w.into_bytes()
    };
    on_packet(&mut world, 1, req(9701));
    drain(&mut a_rx);
    // A second request while the first waits: "already trading".
    on_packet(&mut world, 1, req(9702));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE
    ));
    // After 15 s the request has lapsed on both sides.
    advance_ticks(&mut world, 15 * 10 + 1);
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::commerce::PendingTrade>(&9701)
    );
    on_packet(&mut world, 1, req(9702));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1
    ));
}

/// `SetPrivateStoreListBuy`: an unknown item id nulls the whole list and the
/// store type drops to NONE; a NO_STORE zone refuses the list with the manage
/// window put back.
#[test]
fn a_buy_list_with_an_unknown_item_or_in_a_no_store_zone_opens_nothing() {
    use crate::game_loop::tests::zone_kinds_tests::zone_at_origin;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
    inventory::add_inventory_item(&mut world, 9700, 57, 1000).unwrap();
    drain(&mut rx);
    let store_type = |w: &World| {
        w.objects
            .get_component::<crate::model::Player>(&9700)
            .unwrap()
            .store_type
    };

    on_packet(&mut world, 1, set_buy_list(&[(99_999_999, 1, 1)]));
    assert_eq!(store_type(&world), 0, "unknown id: no store");

    world.data.zone_data.insert(zone_at_origin(
        crate::data::zone_data::ZoneKind::NoStore,
        None,
    ));
    on_packet(&mut world, 1, set_buy_list(&[(57, 1, 1)]));
    assert_eq!(store_type(&world), 0, "NO_STORE: no store");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE
    ));
}

/// `TradeList.addItemByItemId` answers null for an untradeable item, but
/// `SetPrivateStoreListBuy` ignores that: the cost still counts and the store
/// opens with the line simply missing.
#[test]
fn a_buy_list_line_for_an_untradeable_item_is_dropped_but_the_store_opens() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9701, 0);
    inventory::add_inventory_item(&mut world, 9701, 57, 1000).unwrap();
    drain(&mut rx);
    // 6 declares `is_tradable` false.
    assert!(!world.data.item_data.get(6).unwrap().trade_flags.tradable);
    on_packet(&mut world, 1, set_buy_list(&[(6, 1, 1)]));
    let store = world
        .objects
        .get_component::<crate::model::components::commerce::PrivateBuyStore>(&9701)
        .expect("the store opens");
    assert!(store.items.is_empty(), "the untradeable line is left out");
}

/// `ItemSkillsTemplate.onItemUse`: `itemSkill.checkCondition(...)` runs before
/// anything else, and a refused skill is not used — so a potion whose only
/// skill fails its condition is not spent, and the same potion without the
/// condition is.
#[test]
fn an_item_skill_that_fails_its_condition_is_not_used() {
    use crate::model::skill::Skill;
    use crate::model::skill::condition::SkillCondition;
    let used_up = |conditions: Vec<SkillCondition>| -> bool {
        let (mut world, ..) = admin_world();
        world.id_pool = 0x4000_0000..0x4000_0200;
        let mut t = crate::data::item_data::template::ItemTemplate::default();
        t.item_id = 9_900_001;
        t.name = "Test Potion".into();
        t.is_stackable = true;
        t.handler = crate::data::item_data::kinds::ItemHandler::ItemSkillsTemplate;
        t.item_skills = vec![(9_900_002, 1)];
        t.default_action = crate::data::item_data::kinds::ActionType::SkillReduce;
        t.immediate_effect = true;
        world.data.item_data.insert_for_test(t);
        world.data.skill_data.insert_for_test(Skill {
            id: 9_900_002,
            level: 1,
            name: "Test Restore".into(),
            conditions,
            ..Default::default()
        });
        let mut rx = ingame_player_access(&mut world, 1, 9700, 0);
        inventory::add_inventory_item(&mut world, 9700, 9_900_001, 2).unwrap();
        let oid = item_oid(&world, 9700, 9_900_001);
        drain(&mut rx);
        items::handle_use_item(&mut world, 1, &use_item_body(oid));
        inventory::count_of(&world, 9700, 9_900_001) == 1
    };
    assert!(used_up(vec![]), "sanity: without a condition it is spent");
    // No shield equipped: `EquipShield` fails.
    assert!(
        !used_up(vec![SkillCondition::EquipShield]),
        "the failing condition stops the use"
    );
}

/// `Item.isAvailable` beyond the plain flags: an item an open request is using
/// is not available, and while a cast runs whose skill consumes another item
/// (every ordinary skill) nothing is.
#[test]
fn item_availability_drops_processed_items_and_everything_while_casting() {
    use crate::game_loop::helpers::item_available_extras;
    use crate::model::components::commerce::EnchantRequest;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let _rx = ingame_player_access(&mut world, 1, 9700, 0);
    inventory::add_inventory_item(&mut world, 9700, 57, 10).unwrap();
    inventory::add_inventory_item(&mut world, 9700, 71900, 1).unwrap();
    let oid = item_oid(&world, 9700, 71900);
    assert!(item_available_extras(&world, 9700, oid, 71900, false));

    world.objects.add_components(
        &9700,
        EnchantRequest {
            scroll_oid: 0,
            item_oid: oid,
            support_oid: 0,
            processing: false,
        },
    );
    assert!(
        !item_available_extras(&world, 9700, oid, 71900, false),
        "the enchant window is using it"
    );
    world.objects.remove_component::<EnchantRequest>(&9700);

    world.objects.add_components(
        &9700,
        crate::model::components::combat::Casting(crate::model::CastState {
            skill_id: 1556,
            skill_level: 5,
            skill_sub_level: 0,
            target_object_id: 9700,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            from_item: false,
            item_potion: false,
        }),
    );
    assert!(
        !item_available_extras(&world, 9700, oid, 71900, false),
        "a cast that consumes no item empties the list"
    );
}
