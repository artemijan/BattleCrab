use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::offline_trade;
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::social::chat;
use data::model::components::commerce::{PrivateStore, StoreItem};

fn enable_offline(world: &mut World) {
    let cfg = &mut world.cfg.offline_trade;
    cfg.trade_enable = true;
    cfg.craft_enable = true;
    cfg.mode_in_peace_zone = false;
    cfg.mode_no_damage = true;
    cfg.set_name_color = true;
    cfg.name_color = 0x0080_8080;
    cfg.restore_offliners = true;
    cfg.max_days = 0;
    cfg.disconnect_finished = true;
    cfg.store_in_realtime = true;
    cfg.enable_offline_command = true;
}

fn crystal_row() -> data::model::char_data::ItemRow {
    item_row_at(4242, 1458, 5, "INVENTORY", 0)
}

fn open_sell_store(world: &mut World, oid: i32, item_object_id: i32, count: i64, price: i64) {
    world.objects.add_components(
        &oid,
        PrivateStore {
            items: vec![StoreItem {
                object_id: item_object_id,
                item_id: 1458,
                count,
                price,
                enchant: 0,
            }],
            title: "cheap crystals".into(),
            packaged: false,
            locked: false,
        },
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.store_type = 1;
    }
}

fn buy_two(world: &mut World, crystal: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(5001);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(2);
    w.write_i64(100);
    send(world, 2, cop::REQUEST_PRIVATE_STORE_BUY, w.into_bytes());
}

fn shopkeeper(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, 5001, 100, 200, 0);
    // The fixture does not register the account as a login would, and the
    // logout notice depends on that registration.
    world.login.accounts_in_gameserver.insert("bob".into(), 1);
    open_sell_store(world, 5001, 4242, 3, 100);
    rx
}

#[test]
fn a_logout_with_a_store_open_leaves_the_shop_behind() {
    let (mut world, _db_tx, mut db_rx, mut link_rx) = test_world();
    enable_offline(&mut world);
    let _rx = shopkeeper(&mut world);
    drain_db(&mut db_rx);

    handle_logout(&mut world, 1);

    assert!(
        world.clients.get(&1).is_none(),
        "the client is disconnected…"
    );
    assert!(
        world.objects.get_component::<Player>(&5001).is_some(),
        "…but the shop is still standing in the world"
    );
    assert!(
        world.offline_traders.contains_key(&5001),
        "and it is tracked as an unattended shop"
    );
    assert_eq!(
        world.player(5001).name_color,
        0x0080_8080,
        "OfflineSetNameColor recoloured the name"
    );
    assert!(
        drain_rx(&mut link_rx)
            .iter()
            .any(|c| matches!(c, LoginLinkCommand::PlayerLogout { .. })),
        "the login server is told the account left"
    );
    let cmds = drain_db(&mut db_rx);
    let stored = cmds
        .iter()
        .find_map(|c| match c {
            db::DbCommand::StoreOfflineTrader {
                char_id: 5001,
                store_type,
                title,
                items,
                ..
            } => Some((*store_type, title.clone(), items.clone())),
            _ => None,
        })
        .expect("the shop is persisted immediately (realtime storing)");
    assert_eq!(stored.0, 1, "PrivateStoreType.SELL");
    assert_eq!(stored.1, "cheap crystals");
    assert_eq!(
        stored.2,
        vec![(4242, 3, 100)],
        "the line rides as (object id, count, price)"
    );
}

#[test]
fn a_logout_without_a_store_or_the_feature_is_an_ordinary_logout() {
    for (label, trade_enable, has_store) in
        [("no store", true, false), ("feature off", false, true)]
    {
        let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
        enable_offline(&mut world);
        world.cfg.offline_trade.trade_enable = trade_enable;
        let _rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
        if has_store {
            open_sell_store(&mut world, 5001, 4242, 3, 100);
        }
        drain_db(&mut db_rx);

        handle_logout(&mut world, 1);

        assert!(
            world.objects.get_component::<Player>(&5001).is_none(),
            "{label}: the player left the world"
        );
        assert!(world.offline_traders.is_empty(), "{label}");
        assert!(
            !drain_db(&mut db_rx)
                .iter()
                .any(|c| matches!(c, db::DbCommand::StoreOfflineTrader { .. })),
            "{label}: nothing to store"
        );
    }
}

#[test]
fn an_arriving_player_sees_the_unattended_shop() {
    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    let _seller_rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    open_sell_store(&mut world, 5001, 4242, 3, 100);
    handle_logout(&mut world, 1);

    let mut buyer_rx = ingame_player(&mut world, 2, 5002, 120, 200, 0);
    drain(&mut buyer_rx);
    visibility::on_enter_world(&world, 2, 5002);

    let saw = drain(&mut buyer_rx)
        .into_iter()
        .any(|p| p[0] == server_packets::opcodes::CHAR_INFO);
    assert!(saw, "the shop is drawn for the arriving player");
}

#[track_caller]
fn assert_shop_gone(world: &World, db_rx: &mut db::CmdRx, oid: i32, why: &str) {
    assert!(!world.offline_traders.contains_key(&oid), "{why}");
    assert!(
        world.objects.get_component::<Player>(&oid).is_none(),
        "{why}: the player is not in the world"
    );
    assert!(
        drain_db(db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::ClearOfflineTrader { char_id } if *char_id == oid)),
        "{why}: its rows are cleared"
    );
}

#[test]
fn buying_out_an_unattended_shop_sends_it_home() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    enable_offline(&mut world);
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4100_0000..0x4100_0200;
    let _seller_rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let _buyer_rx = ingame_player(&mut world, 2, 5002, 120, 200, 0);
    inventory::add_inventory_item(&mut world, 5001, 1458, 4).unwrap();
    inventory::add_inventory_item(&mut world, 5002, 57, 1000).unwrap();
    let crystal = item_oid(&world, 5001, 1458);
    open_sell_store(&mut world, 5001, crystal, 4, 100);
    handle_logout(&mut world, 1);
    assert!(world.offline_traders.contains_key(&5001));
    drain_db(&mut db_rx);

    buy_two(&mut world, crystal);

    assert!(
        world.offline_traders.contains_key(&5001),
        "a partial sale leaves the shop open"
    );
    let rewritten = drain_db(&mut db_rx)
        .into_iter()
        .find(|c| matches!(c, db::DbCommand::StoreOfflineTrader { char_id: 5001, .. }));
    let Some(db::DbCommand::StoreOfflineTrader { items, .. }) = rewritten else {
        panic!("the rows follow the sale");
    };
    assert_eq!(items, vec![(crystal, 2, 100)], "two crystals left");
    assert_eq!(world.bag(5002).count_of(1458), 2, "the buyer got them");

    buy_two(&mut world, crystal);

    let why = "OfflineDisconnectFinished: a sold-out shop leaves";
    assert_shop_gone(&world, &mut db_rx, 5001, why);
}

#[test]
fn an_unattended_shop_takes_no_damage() {
    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    let _rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let _rx2 = ingame_player(&mut world, 2, 5002, 120, 200, 0);
    open_sell_store(&mut world, 5001, 4242, 3, 100);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&5001) {
        v.cur_hp = 500.0;
    }
    handle_logout(&mut world, 1);

    combat::player_receive_damage(&mut world, 5001, 5002, 300.0);
    assert_eq!(world.vitals(5001).cur_hp, 500.0, "the hit is nullified");

    // A hit makes an attacked shopkeeper stand up and clears the store, so with
    // `OfflineDisconnectFinished` one hit removes the unattended shop.
    world.cfg.offline_trade.mode_no_damage = false;
    combat::player_receive_damage(&mut world, 5001, 5002, 300.0);
    assert!(
        world.objects.get_component::<Player>(&5001).is_none(),
        "a damageable shop is closed and sent home by the first hit"
    );
    assert!(!world.offline_traders.contains_key(&5001));
}

#[test]
fn the_offline_command_confirms_before_detaching() {
    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    drain(&mut rx);

    chat::handle_say2(
        &mut world,
        1,
        &say2_body(".offline", data::enums::ChatType::General.client_id(), None),
    );
    assert!(
        has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::PRIVATE_STORE_ALREADY_CLOSED
        ),
        "refused without a store"
    );
    assert!(world.clients.contains_key(&1));

    open_sell_store(&mut world, 5001, 4242, 3, 100);
    chat::handle_say2(
        &mut world,
        1,
        &say2_body(".offline", data::enums::ChatType::General.client_id(), None),
    );
    let dlg = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
        .expect("the exit-game confirmation");
    assert_eq!(
        i32::from_le_bytes([dlg[1], dlg[2], dlg[3], dlg[4]]),
        i32::from(server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME)
    );
    assert!(world.clients.contains_key(&1), "asking is not leaving");

    send(&mut world, 1, cop::DLG_ANSWER, dlg_answer_body(125, 0, 0));
    assert!(world.clients.contains_key(&1), "answer 0 is a no-op");

    send(&mut world, 1, cop::DLG_ANSWER, dlg_answer_body(125, 1, 0));
    assert!(!world.clients.contains_key(&1), "the client detached");
    assert!(
        world.offline_traders.contains_key(&5001),
        "and the shop is standing"
    );
}

#[test]
fn stored_shops_come_back_at_boot() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    enable_offline(&mut world);
    let now = commons::util::now_millis();

    let mut chr = dummy_char(5001, "Shopkeeper");
    chr.x = 100;
    chr.y = 200;
    chr.items = vec![crystal_row()];
    let mut expired = dummy_char(5002, "Gone");
    expired.x = 100;
    expired.y = 200;

    world.cfg.offline_trade.max_days = 7;
    offline_trade::restore_offline_traders(
        &mut world,
        vec![
            db::OfflineTraderRow {
                char: chr,
                time: now - 3_600_000,
                store_type: 1,
                title: "cheap crystals".into(),
                items: vec![(4242, 5, 250)],
            },
            db::OfflineTraderRow {
                char: expired,
                time: now - 8 * 86_400_000,
                store_type: 1,
                title: "stale".into(),
                items: vec![],
            },
        ],
    );

    assert!(
        world.offline_traders.contains_key(&5001),
        "the fresh shop is back"
    );
    let store = world.comp::<PrivateStore>(5001);
    assert_eq!(store.title, "cheap crystals");
    assert_eq!(
        store.items.first().map(|i| (i.object_id, i.count, i.price)),
        Some((4242, 5, 250)),
        "the line is rebuilt from the stored row"
    );
    assert_eq!(
        world.player(5001).store_type,
        1,
        "and the store byte is set, so shoppers can click it"
    );
    assert_eq!(
        world.offline_traders[&5001].start_time_millis,
        now - 3_600_000,
        "the *original* detach time is kept, so OfflineMaxDays keeps counting"
    );

    let why = "the eight-day-old shop is past OfflineMaxDays";
    assert_shop_gone(&world, &mut db_rx, 5002, why);

    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    world.cfg.offline_trade.restore_offliners = false;
    offline_trade::restore_offline_traders(
        &mut world,
        vec![db::OfflineTraderRow {
            char: dummy_char(5003, "NotComing"),
            time: now,
            store_type: 1,
            title: String::new(),
            items: vec![],
        }],
    );
    assert!(
        world.offline_traders.is_empty(),
        "RestoreOffliners off means no shop comes back"
    );
}

#[test]
fn a_restored_line_needs_the_item_to_still_exist() {
    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    let mut chr = dummy_char(5001, "Shopkeeper");
    chr.items = vec![crystal_row()];

    offline_trade::restore_offline_traders(
        &mut world,
        vec![db::OfflineTraderRow {
            char: chr,
            time: commons::util::now_millis(),
            store_type: 1,
            title: "half gone".into(),
            items: vec![(4242, 5, 250), (9999, 1, 100)],
        }],
    );

    let store = world.comp::<PrivateStore>(5001);
    assert_eq!(
        store.items.len(),
        1,
        "the vanished instance is not restored"
    );
    assert_eq!(store.items[0].object_id, 4242);
}

#[test]
fn entering_the_world_clears_the_stored_shop() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    enable_offline(&mut world);
    let _rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    drain_db(&mut db_rx);

    offline_trade::on_enter_world(&mut world, 5001);

    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::ClearOfflineTrader { char_id: 5001 })),
        "the rows go away when the owner is back"
    );
}

#[test]
fn teleporting_an_offline_shop_completes_without_a_client() {
    let (mut world, _db_tx, ..) = test_world();
    enable_offline(&mut world);
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    open_sell_store(&mut world, 5001, 4242, 3, 100);
    drain(&mut rx);

    send(&mut world, 1, cop::DLG_ANSWER, dlg_answer_body(125, 1, 0));
    assert!(!world.clients.contains_key(&1), "detached");
    assert!(world.offline_traders.contains_key(&5001));

    crate::game_loop::death::teleport_player(&mut world, 5001, 9000, 9000, -1000);

    let p = world.player(5001);
    assert!(
        !p.teleporting,
        "the teleport completed inline — no client will ever send Appearing"
    );
    let pos = world.position(5001);
    assert_eq!((pos.x, pos.y), (9000, 9000), "and it actually moved");
    assert!(
        !world.teleport_watchdog_due.contains_key(&5001),
        "the watchdog is cancelled, not left to expire on a shop that cannot answer"
    );
}

#[test]
fn an_offline_shop_wears_one_of_the_configured_abnormal_effects() {
    const FLAME: i16 = 1;
    const STIGMA: i16 = 2;

    let open_shop = |effects: Vec<i16>| {
        let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
        enable_offline(&mut world);
        world.cfg.offline_trade.abnormal_effects = effects;
        let _rx = shopkeeper(&mut world);
        drain_db(&mut db_rx);
        handle_logout(&mut world, 1);
        abnormal::visual_effects(&world, 5001)
    };

    assert!(
        open_shop(Vec::new()).is_empty(),
        "an empty list marks nothing"
    );

    let worn = open_shop(vec![FLAME, STIGMA]);
    assert_eq!(worn.len(), 1, "Java picks one at random, not all of them");
    assert!(
        worn[0] == FLAME || worn[0] == STIGMA,
        "and it is one of the configured ones: {worn:?}"
    );

    assert_eq!(open_shop(vec![STIGMA]), vec![STIGMA]);
}

#[test]
fn a_shop_restored_at_boot_has_what_was_delivered_during_it() {
    let (mut world, ..) = test_world();
    enable_offline(&mut world);
    insert_adena_template(&mut world);
    let (ready, _released) = tokio::sync::oneshot::channel();
    world.login.ready = Some(ready);
    let mut parcel = Inventory::default();
    parcel.insert_instance(&world.data.item_data, 0x4100_0000, 57, 700, 0, -1);
    delivery::hand_over(&mut world, 5001, Container::Bag, &parcel);

    let mut chr = dummy_char(5001, "Shopkeeper");
    chr.items = vec![crystal_row()];
    handle_db_event(
        &mut world,
        DbEvent::OfflineTradersLoaded {
            traders: vec![db::OfflineTraderRow {
                char: chr,
                time: commons::util::now_millis(),
                store_type: 1,
                title: String::new(),
                items: vec![(4242, 5, 250)],
            }],
        },
    );

    assert!(world.offline_traders.contains_key(&5001));
    assert_eq!(item_count(&world, 5001, 57), 700);
    assert_eq!(item_count(&world, 5001, 1458), 5);
    assert!(world.boot_deliveries.is_empty(), "only needed for the boot");
}
