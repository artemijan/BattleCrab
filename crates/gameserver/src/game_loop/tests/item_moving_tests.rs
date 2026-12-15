//! R12b: the item-moving handlers re-ported against Salvation's Java.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::commerce::shop;
use crate::model::components::player::AdminFlags;
use crate::network::server_packets::sm_ids;

const P: i32 = 7993;
const Q: i32 = 7994;
/// Item 18103, which skill 12012 "Check Item" consumes once it lands
/// (`SKILL_REDUCE_ON_SKILL_SUCCESS`).
const CHECKED: i32 = 18103;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_1000;
    let mut rx = ingame_player(&mut world, 1, P, 1000, 1000, -3000);
    let adena = inventory::add_inventory_item(&mut world, P, ADENA_ID, 2_000_000).unwrap()[0];
    drain(&mut rx);
    (world, rx, adena)
}

fn drop_packet(oid: i32, count: i64) -> Vec<u8> {
    let mut p = vec![crate::network::client_packets::opcodes::REQUEST_DROP_ITEM];
    p.extend_from_slice(&oid.to_le_bytes());
    p.extend_from_slice(&count.to_le_bytes());
    for v in [1010i32, 1000, -3000] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

fn held(world: &World, oid: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&P)
        .and_then(|inv| inv.by_object_id(oid))
        .map_or(0, |it| it.count)
}

#[test]
fn an_invulnerable_player_cannot_drop() {
    let (mut world, mut rx, adena) = world();
    world.objects.add_components(
        &P,
        AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    on_packet(&mut world, 1, drop_packet(adena, 10));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
    ));
    assert_eq!(held(&world, adena), 2_000_000);

    // `PlayerSpawnProtection = 0` turns the refusal off.
    world.cfg.character.player_spawn_protection = 0;
    world.tick += 20; // past the drop flood protector
    on_packet(&mut world, 1, drop_packet(adena, 10));
    assert_eq!(held(&world, adena), 2_000_000 - 10);
}

#[test]
fn an_access_level_without_transactions_cannot_drop() {
    let (mut world, mut rx, adena) = world();
    world
        .data
        .admin
        .insert_level_for_test(crate::data::admin_data::AccessLevel {
            level: 30,
            allow_transaction: false,
            ..Default::default()
        });
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .access_level = 30;
    on_packet(&mut world, 1, drop_packet(adena, 10));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::NOTHING_HAPPENED));
    assert!(
        out.iter()
            .any(|p| contains_utf16(p, "Transactions are disabled for your Access Level."))
    );
    assert_eq!(held(&world, adena), 2_000_000);
}

#[test]
fn a_pending_trade_blocks_the_drop() {
    let (mut world, mut rx, adena) = world();
    let _q = ingame_player(&mut world, 2, Q, 1010, 1000, -3000);
    crate::game_loop::character::requests::on_transaction_request(&mut world, Q, P);
    on_packet(&mut world, 1, drop_packet(adena, 10));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM
    ));
    assert_eq!(held(&world, adena), 2_000_000);
}

#[test]
fn the_item_a_cast_consumes_cannot_be_dropped() {
    let (mut world, mut rx, _adena) = world();
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(12012, 1).unwrap().clone());
    let checked = inventory::add_inventory_item(&mut world, P, CHECKED, 1).unwrap()[0];
    let cast = |world: &mut World, skill_id: i32| {
        world.objects.add_components(
            &P,
            crate::model::components::combat::Casting(crate::model::CastState {
                skill_id,
                skill_level: 1,
                skill_sub_level: 0,
                target_object_id: P,
                seq: 1,
                launched: false,
                cancel_ms: 0,
                cool_ms: 0,
                trigger_item_object_id: 0,
                item_potion: false,
            }),
        );
    };
    cast(&mut world, 12012);
    drain(&mut rx);
    on_packet(&mut world, 1, drop_packet(checked, 1));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED
    ));
    assert_eq!(held(&world, checked), 1);

    // Another skill's cast (one the player does not know) lets it go.
    cast(&mut world, 3);
    world.tick += 20; // past the drop flood protector
    on_packet(&mut world, 1, drop_packet(checked, 1));
    assert_eq!(held(&world, checked), 0);
}

#[test]
fn a_million_adena_drop_warns_the_gms() {
    let (mut world, _rx, adena) = world();
    let mut gm_rx = ingame_player(&mut world, 2, Q, 5000, 5000, -3000);
    world
        .data
        .admin
        .insert_level_for_test(crate::data::admin_data::AccessLevel {
            level: 100,
            is_gm: true,
            ..Default::default()
        });
    world
        .objects
        .get_component_mut::<Player>(&Q)
        .unwrap()
        .access_level = 100;
    drain(&mut gm_rx);
    on_packet(&mut world, 1, drop_packet(adena, 999_999));
    assert!(
        !drain(&mut gm_rx)
            .iter()
            .any(|p| contains_utf16(p, "adena at"))
    );
    world.tick += 20; // past the drop flood protector
    on_packet(&mut world, 1, drop_packet(adena, 1_000_000));
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|p| contains_utf16(p, "(1000000)adena at (1010,1000,-3000)"))
    );
}

// --- the warehouse ---------------------------------------------------------

fn wh_packet(opcode: u8, lines: &[(i32, i64)]) -> Vec<u8> {
    let mut p = vec![opcode];
    p.extend_from_slice(&(lines.len() as i32).to_le_bytes());
    for (oid, count) in lines {
        p.extend_from_slice(&oid.to_le_bytes());
        p.extend_from_slice(&count.to_le_bytes());
    }
    p
}

fn deposit(world: &mut World, lines: &[(i32, i64)]) {
    world.tick += 20; // past the transaction flood protector
    let p = wh_packet(
        crate::network::client_packets::opcodes::SEND_WARE_HOUSE_DEPOSIT_LIST,
        lines,
    );
    on_packet(world, 1, p);
}

fn warehoused(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<crate::model::inventory::Warehouse>(&P)
        .map_or(0, |w| w.0.count_of(item_id))
}

fn open_private(world: &mut World) {
    crate::game_loop::commerce::warehouse::set_active(
        world,
        P,
        crate::model::components::commerce::ActiveWarehouse::Private,
    );
}

#[test]
fn the_warehouse_needs_its_keeper_in_reach() {
    let (mut world, mut rx, adena) = world();
    open_private(&mut world);
    deposit(&mut world, &[(adena, 100)]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_FAILED_AT_SENDING_THE_PACKAGE_BECAUSE_YOU_ARE_TOO_FAR_FROM_THE_WAREHOUSE
    ));
    assert_eq!(warehoused(&world, ADENA_ID), 0);

    stand_at_warehouse_keeper(&mut world, P, NPC_OID);
    // A cast in progress fails `canInteract` too.
    world.objects.add_components(
        &P,
        crate::model::components::combat::Casting(crate::model::CastState {
            skill_id: 3,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: P,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            item_potion: false,
        }),
    );
    deposit(&mut world, &[(adena, 100)]);
    assert_eq!(warehoused(&world, ADENA_ID), 0);
    world
        .objects
        .remove_component::<crate::model::components::combat::Casting>(&P);
    deposit(&mut world, &[(adena, 100)]);
    assert_eq!(warehoused(&world, ADENA_ID), 100);
    assert_eq!(held(&world, adena), 2_000_000 - 100 - 30, "the 30 fee");
}

#[test]
fn nothing_moves_before_a_warehouse_is_opened() {
    let (mut world, _rx, adena) = world();
    stand_at_warehouse_keeper(&mut world, P, NPC_OID);
    deposit(&mut world, &[(adena, 100)]);
    assert_eq!(held(&world, adena), 2_000_000);
}

#[test]
fn an_open_trade_keeps_the_deposit_fee() {
    // F128: Java takes the fee and then returns on the open trade.
    let (mut world, _rx, adena) = world();
    open_private(&mut world);
    stand_at_warehouse_keeper(&mut world, P, NPC_OID);
    world.objects.add_components(
        &P,
        crate::model::components::commerce::Trade {
            partner: Q,
            ..Default::default()
        },
    );
    deposit(&mut world, &[(adena, 100)]);
    assert_eq!(held(&world, adena), 2_000_000);
}

#[test]
fn a_deposit_flood_says_so() {
    let (mut world, mut rx, adena) = world();
    world.cfg.flood_protector = crate::config::flood_protector::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorTransactionInterval = 100\n",
        ),
    );
    open_private(&mut world);
    stand_at_warehouse_keeper(&mut world, P, NPC_OID);
    deposit(&mut world, &[(adena, 100)]);
    drain(&mut rx);
    let p = wh_packet(
        crate::network::client_packets::opcodes::SEND_WARE_HOUSE_DEPOSIT_LIST,
        &[(adena, 100)],
    );
    on_packet(&mut world, 1, p);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "You are depositing items too fast."))
    );
    assert_eq!(warehoused(&world, ADENA_ID), 100);
}

#[test]
fn a_withdrawal_past_the_weight_limit_is_refused() {
    let (mut world, mut rx, _adena) = world();
    open_private(&mut world);
    stand_at_warehouse_keeper(&mut world, P, NPC_OID);
    let potions = world.alloc_object_id().unwrap();
    {
        let World { objects, data, .. } = &mut world;
        objects
            .get_component_mut::<crate::model::inventory::Warehouse>(&P)
            .unwrap()
            .0
            .add_item(&data.item_data, potions, 1060, 1_000_000);
    }
    world.tick += 20;
    let p = wh_packet(
        crate::network::client_packets::opcodes::SEND_WARE_HOUSE_WITH_DRAW_LIST,
        &[(potions, 1_000_000)],
    );
    on_packet(&mut world, 1, p);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT
    ));
    assert_eq!(warehoused(&world, 1060), 1_000_000);
}

// --- the merchant packets: RequestBuyItem / RequestSellItem / RequestRefundItem

fn potions_of(world: &World) -> i64 {
    count_of_item(world, 3001, 1061)
}

#[test]
fn buying_too_fast_says_so() {
    let (mut world, _db_rx, mut rx) = shop_world();
    world.cfg.flood_protector = crate::config::flood_protector::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorTransactionInterval = 100\n",
        ),
    );
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 1)]));
    drain(&mut rx);
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 1)]));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "You are buying too fast."))
    );
    assert_eq!(potions_of(&world), 1);
}

#[test]
fn a_criminal_cannot_shop() {
    let (mut world, _db_rx, mut rx) = shop_world();
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .reputation = -1;
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 1)]));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert_eq!(potions_of(&world), 0);
    assert_eq!(adena_of(&world, 3001), 1000);
}

#[test]
fn a_gm_shops_with_no_merchant_targeted() {
    let (mut world, _db_rx, mut rx) = shop_world();
    world
        .data
        .admin
        .insert_level_for_test(crate::data::admin_data::AccessLevel {
            level: 100,
            is_gm: true,
            ..Default::default()
        });
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .access_level = 100;
    handle_request_target_canceld(&mut world, 1, &target_canceld_body(true));
    drain(&mut rx);
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 2)]));
    assert_eq!(potions_of(&world), 2);
    assert_eq!(adena_of(&world, 3001), 980);
}

#[test]
fn a_teleporter_is_a_merchant_too() {
    let (mut world, _db_rx, mut rx) = shop_world();
    world.objects.despawn(&NPC_OID);
    add_test_npc(&mut world, NPC_OID, 30001, "Teleporter", 5, 100, 0, 0);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(1061, 1)]));
    assert_eq!(potions_of(&world), 1);
}

#[test]
fn a_malformed_sell_list_fails_the_action() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let mut body = sell_body(3, &[(1, 1061, 1)]);
    body.push(0);
    shop::handle_request_sell_item(&mut world, 1, &body);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
}

#[test]
fn refund_needs_room_in_the_bag() {
    let (mut world, _db_rx, mut rx) = shop_world();
    let potions = inventory::add_inventory_item(&mut world, 3001, 1061, 4).unwrap()[0];
    world.tick += 20;
    shop::handle_request_sell_item(&mut world, 1, &sell_body(3, &[(potions, 1061, 4)]));
    assert_eq!(shop::refund_items_of(&world, 3001).len(), 1);
    world.cfg.character.inventory_max_no_dwarf = 0;
    world.cfg.character.inventory_max_dwarf = 0;
    drain(&mut rx);
    world.tick += 20;
    shop::handle_request_refund_item(&mut world, 1, &refund_body(3, &[0]));
    assert!(has_sm(&drain(&mut rx), sm_ids::YOUR_INVENTORY_IS_FULL));
    assert_eq!(shop::refund_items_of(&world, 3001).len(), 1);
}

// --- RequestPrivateStoreBuy / RequestPrivateStoreSell

/// `P` opens a sell store of 10 D crystals at `price`; `Q` stands next to it
/// with 1,000 adena. Returns the crystals' object id and `Q`'s receiver.
fn sell_store(world: &mut World, price: i64) -> (i32, UnboundedReceiver<bytes::Bytes>) {
    let crystals = inventory::add_inventory_item(world, P, 1458, 10).unwrap()[0];
    world.objects.add_components(
        &P,
        crate::model::components::commerce::PrivateStore {
            items: vec![crate::model::components::commerce::StoreItem {
                object_id: crystals,
                item_id: 1458,
                count: 10,
                price,
                enchant: 0,
            }],
            title: "crystals".into(),
            packaged: false,
            locked: false,
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .store_type = 1;
    let mut rx = ingame_player(world, 2, Q, 1050, 1000, -3000);
    inventory::add_inventory_item(world, Q, ADENA_ID, 1000);
    drain(&mut rx);
    (crystals, rx)
}

fn store_buy(world: &mut World, oid: i32, count: i64, price: i64) {
    let mut p = vec![crate::network::client_packets::opcodes::REQUEST_PRIVATE_STORE_BUY];
    p.extend_from_slice(&P.to_le_bytes());
    p.extend_from_slice(&1i32.to_le_bytes());
    p.extend_from_slice(&oid.to_le_bytes());
    p.extend_from_slice(&count.to_le_bytes());
    p.extend_from_slice(&price.to_le_bytes());
    world.tick += 20;
    on_packet(world, 2, p);
}

fn crystals_of(world: &World, oid: i32) -> i64 {
    count_of_item(world, oid, 1458)
}

#[test]
fn a_store_sale_tells_both_sides() {
    let (mut world, mut seller_rx, _) = world();
    let (crystals, mut buyer_rx) = sell_store(&mut world, 10);
    drain(&mut seller_rx);
    store_buy(&mut world, crystals, 3, 10);
    assert_eq!(crystals_of(&world, Q), 3);
    let to_seller = drain(&mut seller_rx);
    assert!(has_sm(&to_seller, sm_ids::C1_PURCHASED_S3_S2_S));
    assert!(to_seller.iter().any(|p| {
        p[0] == server_packets::opcodes::EX
            && i16::from_le_bytes([p[1], p[2]])
                == server_packets::opcodes::EX_PRIVATE_STORE_SELLING_RESULT
    }));
    assert!(has_sm(
        &drain(&mut buyer_rx),
        sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1
    ));
}

#[test]
fn an_overflowing_purchase_locks_the_store() {
    let (mut world, _seller_rx, _) = world();
    let max = world.cfg.character.max_adena;
    let (crystals, mut buyer_rx) = sell_store(&mut world, max / 2 + 1);
    store_buy(&mut world, crystals, 2, max / 2 + 1);
    assert!(
        drain(&mut buyer_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    assert!(
        world
            .objects
            .get_component::<crate::model::components::commerce::PrivateStore>(&P)
            .unwrap()
            .locked
    );
    // A purchase that would fit is refused too, once locked.
    inventory::add_inventory_item(&mut world, Q, ADENA_ID, max);
    store_buy(&mut world, crystals, 1, max / 2 + 1);
    assert_eq!(crystals_of(&world, Q), 0);
}

#[test]
fn an_access_level_without_transactions_cannot_buy_from_a_store() {
    let (mut world, _seller_rx, _) = world();
    let (crystals, mut buyer_rx) = sell_store(&mut world, 10);
    world
        .data
        .admin
        .insert_level_for_test(crate::data::admin_data::AccessLevel {
            level: 30,
            allow_transaction: false,
            ..Default::default()
        });
    world
        .objects
        .get_component_mut::<Player>(&Q)
        .unwrap()
        .access_level = 30;
    store_buy(&mut world, crystals, 1, 10);
    assert!(
        drain(&mut buyer_rx)
            .iter()
            .any(|p| contains_utf16(p, "Transactions are disabled for your Access Level."))
    );
    assert_eq!(crystals_of(&world, Q), 0);
}

#[test]
fn a_sold_out_store_closes_without_reopening_the_window() {
    let (mut world, _seller_rx, _) = world();
    let (crystals, mut buyer_rx) = sell_store(&mut world, 10);
    store_buy(&mut world, crystals, 10, 10);
    assert_eq!(crystals_of(&world, Q), 10);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&P)
            .unwrap()
            .store_type,
        0
    );
    assert!(
        !drain(&mut buyer_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_LIST)
    );
}

#[test]
fn an_event_registrant_cannot_buy_from_a_store() {
    let (mut world, _seller_rx, _) = world();
    let (crystals, mut buyer_rx) = sell_store(&mut world, 10);
    world
        .objects
        .get_component_mut::<Player>(&Q)
        .unwrap()
        .on_event = true;
    store_buy(&mut world, crystals, 1, 10);
    assert!(drain(&mut buyer_rx).iter().any(|p| contains_utf16(
        p,
        "You cannot open a private store while participating in an event."
    )));
    assert_eq!(crystals_of(&world, Q), 0);
}
