//! The NPC shop window: buying, selling and the refund container.

use super::*;
use commons::unsigned::ToUnsigned;

/// The player's adena, and how many they hold of each of two items.
fn money_and_goods(world: &World, items: [i32; 2]) -> (i64, [i64; 2]) {
    let held = items.map(|id| count_of_item(world, 3001, id));
    (adena_of(world, 3001), held)
}

/// A purchase debits adena, adds the items, and answers with the
/// InventoryUpdate/inven-weight/sell-refresh/SM-4358 tail; the guards
/// (wrong quantity, empty purse, no merchant target) refuse cleanly.
#[test]
fn request_buy_item_purchases_and_guards() {
    let (mut world, _db_rx, mut rx) = shop_world();

    // 1 Cloth Cap (100) + 5 potions (50) = 150 adena.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(41, 1), (1061, 5)]));
    assert_eq!(money_and_goods(&world, [41, 1061]), (850, [1, 5]));
    let pkts = drain(&mut rx);
    assert!(pkts.iter().any(|p| p[0] == 0x21), "InventoryUpdate");
    assert!(
        pkts.iter().any(|p| is_ex(p, 0x166)),
        "ExUserInfoInvenWeight"
    );
    let sell_done = pkts
        .iter()
        .find(|p| is_ex(p, network::trade::EX_BUY_SELL_LIST))
        .expect("sell refresh");
    assert_eq!(*sell_done.last().unwrap(), 1, "done flag");
    assert!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_TRADE_WAS_SUCCESSFUL)
    );

    // Non-stackable quantity > 1: SM 1036, nothing purchased.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(41, 2)]));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED)
    );
    assert_eq!(adena_of(&world, 3001), 850);

    // Too expensive: SM 279.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 100)]));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA)
    );
    assert_eq!(adena_of(&world, 3001), 850);

    // Off-list item: no charge, and the probe now punishes (the illegal-action
    // warning line is the only reply — no inventory or trade packet).
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(702, 1)]));
    let pkts = drain(&mut rx);
    assert!(!pkts.iter().any(|p| p[0] == 0x21), "no InventoryUpdate");
    assert_eq!(adena_of(&world, 3001), 850);

    // No merchant targeted: ActionFailed.
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    drain(&mut rx);
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 1)]));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert_eq!(adena_of(&world, 3001), 850);
}

/// Parse the `ExBuySellList` SELL window: the sell tab as `(item_id, price)`
/// and the refund tab as `(item_id, count, index, price)`.
fn parse_sell_window(p: &[u8]) -> (Vec<(i32, i64)>, Vec<(i32, i64, i32, i64)>) {
    assert_eq!(p[0], 0xFE);
    assert_eq!(
        i16::from_le_bytes(p[1..3].try_into().unwrap()),
        network::trade::EX_BUY_SELL_LIST
    );
    let i16at = |o: usize| i16::from_le_bytes(p[o..o + 2].try_into().unwrap());
    let i32at = |o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
    let i64at = |o: usize| i64::from_le_bytes(p[o..o + 8].try_into().unwrap());
    assert_eq!(i32at(3), 1, "type SELL");
    let mut o = 11usize; // type + inventory slots
    let mut sell = Vec::new();
    let n = i16at(o).to_usize();
    o += 2;
    for _ in 0..n {
        // write_item_entry is 43 bytes: item id at +5, the price follows.
        sell.push((i32at(o + 5), i64at(o + 43)));
        o += 51;
    }
    let mut refund = Vec::new();
    let rn = i16at(o).to_usize();
    o += 2;
    for _ in 0..rn {
        refund.push((i32at(o + 5), i64at(o + 10), i32at(o + 43), i64at(o + 47)));
        o += 55;
    }
    (sell, refund)
}

/// The SELL-window packet (type 1) among the drained packets.
fn sell_window_of(pkts: &[Vec<u8>]) -> Vec<u8> {
    pkts.iter()
        .filter(|p| is_ex(p, network::trade::EX_BUY_SELL_LIST))
        .find(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()) == 1)
        .expect("sell window")
        .clone()
}

/// `count` of a new item the shop tests sell, in 3001's bag.
fn own_goods(world: &mut World, item_id: i32, price: Option<i64>, count: i64) -> i32 {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id,
            name: format!("Goods {item_id}"),
            kind: data::item_data::kinds::ItemKind::Etc,
            is_stackable: count > 1,
            is_sellable: price.is_some(),
            price: price.unwrap_or(0),
            ..Default::default()
        });
    inventory::add_inventory_item(world, 3001, item_id, count);
    item_oid(world, 3001, item_id)
}

/// A non-sellable item (`is_sellable=false`, e.g. the event Agathion
/// bracelets) is hidden from the sell tab and refused by `RequestSellItem`.
#[test]
fn an_unsellable_item_is_hidden_and_not_bought() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let bracelet = own_goods(&mut world, 9001, None, 1);
    own_goods(&mut world, 9002, Some(200), 1);
    own_goods(&mut world, 9003, Some(60), 10);
    drain(&mut rx);

    // The bracelet is invisible in the sell tab; the sellables are priced /2.
    shop::show_buy_window(&mut world, 1, 3001, NPC_OID, 3);
    let (sell, refund) = parse_sell_window(&sell_window_of(&drain(&mut rx)));
    assert!(!sell.iter().any(|&(id, _)| id == 9001), "unsellable hidden");
    assert!(sell.contains(&(9002, 100)), "sword at price/2");
    assert!(sell.contains(&(9003, 30)), "potion at price/2");
    assert!(refund.is_empty(), "refund tab starts empty");

    // Selling the non-sellable bracelet skips the line silently; Java still
    // ends on the sell-window refresh and "The trade was successful.".
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_sell_item(&mut world, 1, &sell_body(3, &[(bracelet, 9001, 1)]));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, network::trade::EX_BUY_SELL_LIST)),
        "the sell window is redrawn"
    );
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::THE_TRADE_WAS_SUCCESSFUL
    ));
    assert_eq!(count_of_item(&world, 3001, 9001), 1);
    assert_eq!(adena_of(&world, 3001), 1000);
}

/// Sellable items sell for reference-price/2, land in the refund tab, and
/// `RequestRefundItem` buys them back for the same price (Java
/// `Config.ALLOW_REFUND=True` on this dist).
#[test]
fn a_sale_is_refunded_for_the_same_price() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let sword_oid = own_goods(&mut world, 9002, Some(200), 1);
    let potion_oid = own_goods(&mut world, 9003, Some(60), 10);
    world.bag_mut(3001).set_item_enchant(sword_oid, 5);
    drain(&mut rx);

    // Sell the +5 sword and 4 potions: 100 + 4*30 = 220 adena, both chunks
    // appear in the refund tab (the partial stack under a fresh object id).
    world.tick += 20; // past the Transaction flood protector
    let sale = sell_body(3, &[(sword_oid, 9002, 1), (potion_oid, 9003, 4)]);
    send(&mut world, 1, cop::REQUEST_SELL_ITEM, sale);
    assert_eq!(money_and_goods(&world, [9002, 9003]), (1220, [0, 6]));
    let pkts = drain(&mut rx);
    assert!(pkts.iter().any(|p| p[0] == 0x21), "InventoryUpdate");
    let (_, refund) = parse_sell_window(&sell_window_of(&pkts));
    assert_eq!(refund, vec![(9002, 1, 0, 100), (9003, 4, 1, 120)]);
    let refund_items = shop::refund_items_of(&world, 3001);
    assert_eq!(refund_items[0].object_id, sword_oid, "identity kept");
    assert_eq!(refund_items[0].enchant_level, 5, "enchant kept");
    assert_ne!(
        refund_items[1].object_id, potion_oid,
        "split stack gets a fresh object id"
    );

    // Buy the potions back: 120 adena, the chunk merges into the stack.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_refund_item(&mut world, 1, &refund_body(3, &[1]));
    assert_eq!(adena_of(&world, 3001), 1100);
    assert_eq!(count_of_item(&world, 3001, 9003), 10);
    let (_, refund) = parse_sell_window(&sell_window_of(&drain(&mut rx)));
    assert_eq!(refund, vec![(9002, 1, 0, 100)], "sword re-indexed at 0");

    // Buy the sword back: same object id, enchant intact, refund tab empty.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_refund_item(&mut world, 1, &refund_body(3, &[0]));
    assert_eq!(adena_of(&world, 3001), 1000);
    assert_eq!(count_of_item(&world, 3001, 9002), 1);
    let sword = inv_item(&world, 3001, 9002).expect("sword restored");
    assert_eq!(sword.object_id, sword_oid);
    assert_eq!(sword.enchant_level, 5);
    let (_, refund) = parse_sell_window(&sell_window_of(&drain(&mut rx)));
    commons::assert_empty!(refund);
}

/// `RequestRefundItem` refuses a slot that is not there, and a buyer with no
/// merchant targeted.
#[test]
fn a_refund_wants_a_slot_and_a_merchant() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let sword = own_goods(&mut world, 9002, Some(200), 1);
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_sell_item(&mut world, 1, &sell_body(3, &[(sword, 9002, 1)]));
    assert_eq!(adena_of(&world, 3001), 1100);

    // A bad slot refuses the whole request with an illegal-action punish.
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_refund_item(&mut world, 1, &refund_body(3, &[5]));
    drain(&mut rx);
    assert_eq!(adena_of(&world, 3001), 1100);
    assert_eq!(shop::refund_items_of(&world, 3001).len(), 1);

    // No merchant targeted: refund refused.
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    drain(&mut rx);
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_refund_item(&mut world, 1, &refund_body(3, &[0]));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert_eq!(adena_of(&world, 3001), 1100);
}

/// A stackable sold again and again is one refund entry: `transferItem`
/// into `PlayerRefund` merges the stack.
#[test]
fn refund_stacks_merge() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let potion_oid = own_goods(&mut world, 9003, Some(60), 20);
    for _ in 0..13 {
        world.tick += 20; // past the Transaction flood protector
        shop::handle_request_sell_item(&mut world, 1, &sell_body(3, &[(potion_oid, 9003, 1)]));
    }
    drain(&mut rx);
    assert_eq!(count_of_item(&world, 3001, 9003), 7);
    let refund = shop::refund_items_of(&world, 3001);
    assert_eq!(refund.len(), 1, "one entry");
    assert_eq!(refund[0].count, 13, "holding every potion sold");
}
