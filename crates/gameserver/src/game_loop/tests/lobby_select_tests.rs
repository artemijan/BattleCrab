//! `CharacterSelect` enters the world with the character's row as it stands
//! after its last save, never with the copy the lobby read for its list.

use super::lobby_tests::{at_lobby, slot_body};
use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::client::lobby::delete::handle_character_delete;
use crate::game_loop::items::delivery::{self, Container};
use data::model::components::commerce::{PrivateStore, StoreItem};
use network::client_packets::opcodes as cop;
use network::server_packets::opcodes;

const OWNER: i32 = 9810;
const OTHER: i32 = 9811;
const CRYSTAL: i32 = 1458;

/// OWNER (client 1) holds 10 Crystal D, OTHER (client 2) a purse of adena.
/// Also OWNER's row as a list read now would show it.
fn two_players() -> (
    World,
    db::CmdRx,
    CharData,
    Vec<UnboundedReceiver<bytes::Bytes>>,
) {
    let (mut world, _db_tx, mut db_rx, _link) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let a = ingame_player_access(&mut world, 1, OWNER, 0);
    let b = ingame_player_access(&mut world, 2, OTHER, 0);
    inventory::add_inventory_item(&mut world, OWNER, CRYSTAL, 10).unwrap();
    inventory::add_inventory_item(&mut world, OTHER, 57, 10_000).unwrap();
    let mut listed = dummy_char(OWNER, "Owner");
    listed.items = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .to_rows();
    assert_eq!(crystals_in(&listed), 10);
    drain_db(&mut db_rx);
    (world, db_rx, listed, vec![a, b])
}

fn crystals_in(chr: &CharData) -> i64 {
    chr.items
        .iter()
        .filter(|r| r.item_id == CRYSTAL)
        .map(|r| r.count)
        .sum()
}

/// Play the DB thread for one select: `listed` with the items of the last
/// save queued before the read, handed back as the answer.
fn run_select(world: &mut World, db_rx: &mut db::CmdRx, client_id: u32, listed: &CharData) {
    let mut row = listed.clone();
    let mut answer = None;
    for cmd in drain_db(db_rx) {
        match cmd {
            db::DbCommand::StorePlayer { save } if save.base.object_id == row.object_id => {
                row.items = save.items;
            }
            db::DbCommand::StorePlayers { saves } => {
                if let Some(save) = saves
                    .into_iter()
                    .find(|s| s.base.object_id == row.object_id)
                {
                    row.items = save.items;
                }
            }
            db::DbCommand::LoadSelectedCharacter { char_id, .. } if char_id == row.object_id => {
                answer = Some(row.clone());
            }
            _ => {}
        }
    }
    if let Some(row) = answer {
        answer_select(world, client_id, Some(row));
    }
}

fn is_pending(world: &World, client_id: u32) -> bool {
    matches!(world.clients.get(&client_id),
        Some(ClientSession::InLobby(s)) if s.state.pending_select.is_some())
}

fn is_entering(world: &World, client_id: u32) -> bool {
    matches!(
        world.clients.get(&client_id),
        Some(ClientSession::Entering(_))
    )
}

fn one_int(op: u8, v: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(op);
    w.write_i32(v);
    w.into_bytes()
}

/// **Item copy by reconnecting.** Trade everything away, drop the connection
/// mid-fight, be back at the character list before the combat time is over
/// and select after it: the list was read before the save.
#[test]
fn items_traded_away_do_not_come_back_through_a_reconnect() {
    let (mut world, mut db_rx, listed, _rx) = two_players();
    let crystal = item_oid(&world, OWNER, CRYSTAL);
    on_packet(&mut world, 1, one_int(cop::TRADE_REQUEST, OTHER));
    on_packet(&mut world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    let mut w = PacketWriter::new();
    w.write_u8(cop::ADD_TRADE_ITEM);
    w.write_i32(0);
    w.write_i32(crystal);
    w.write_i64(10);
    on_packet(&mut world, 1, w.into_bytes());
    on_packet(&mut world, 1, one_int(cop::TRADE_DONE, 1));
    on_packet(&mut world, 2, one_int(cop::TRADE_DONE, 1));
    assert_eq!(item_count(&world, OTHER, CRYSTAL), 10, "traded");

    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&OWNER)
        .unwrap()
        .stance_until_tick = world.tick + 100;
    on_disconnect(&mut world, 1);
    assert!(world.objects.has_component::<Player>(&OWNER), "lingers");

    let _out = at_lobby(&mut world, 3, vec![listed.clone()]);
    advance_ticks(&mut world, crate::game_loop::combat::COMBAT_STANCE_TICKS);
    assert!(
        !world.objects.has_component::<Player>(&OWNER),
        "saved, gone"
    );

    handle_character_select(&mut world, 3, &slot_body(0));
    run_select(&mut world, &mut db_rx, 3, &listed);
    handle_enter_world(&mut world, 3);

    assert!(world.objects.has_component::<Player>(&OWNER));
    assert_eq!(item_count(&world, OWNER, CRYSTAL), 0, "not copied");
    assert_eq!(item_count(&world, OTHER, CRYSTAL), 10);
}

/// The same through an offline shop: its owner sits at the character list
/// while it sells out and leaves, or (`OfflineDisconnectSameAccount`) while
/// the list itself, read before the save, evicts it.
#[test]
fn items_sold_by_an_offline_shop_do_not_come_back_to_its_owner() {
    for same_account in [false, true] {
        let (mut world, mut db_rx, listed, _rx) = two_players();
        let cfg = &mut world.cfg.offline_trade;
        cfg.trade_enable = true;
        cfg.mode_in_peace_zone = false;
        cfg.disconnect_finished = true;
        cfg.store_in_realtime = true;
        cfg.disconnect_same_account = same_account;
        let crystal = item_oid(&world, OWNER, CRYSTAL);
        world.objects.add_components(
            &OWNER,
            PrivateStore {
                items: vec![StoreItem {
                    object_id: crystal,
                    item_id: CRYSTAL,
                    count: 10,
                    price: 100,
                    enchant: 0,
                }],
                title: String::new(),
                packaged: false,
                locked: false,
            },
        );
        world
            .objects
            .get_component_mut::<Player>(&OWNER)
            .unwrap()
            .store_type = 1;
        handle_logout(&mut world, 1);
        assert!(world.offline_traders.contains_key(&OWNER));

        // With the setting on the shop goes as the list arrives, so it can
        // only have sold before; with it off it sells out under the list.
        let sold = if same_account { 4 } else { 10 };
        let _out = at_lobby(&mut world, 3, vec![]);
        if !same_account {
            on_characters_loaded(&mut world, 3, "bob".into(), vec![listed.clone()], true);
            assert!(world.offline_traders.contains_key(&OWNER), "left alone");
        }
        let mut w = PacketWriter::new();
        w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
        w.write_i32(OWNER);
        w.write_i32(1);
        w.write_i32(crystal);
        w.write_i64(sold);
        w.write_i64(100);
        on_packet(&mut world, 2, w.into_bytes());
        assert_eq!(item_count(&world, OTHER, CRYSTAL), sold, "sold");
        if same_account {
            on_characters_loaded(&mut world, 3, "bob".into(), vec![listed.clone()], true);
        }
        assert!(!world.objects.has_component::<Player>(&OWNER), "shop gone");

        handle_character_select(&mut world, 3, &slot_body(0));
        run_select(&mut world, &mut db_rx, 3, &listed);
        handle_enter_world(&mut world, 3);

        assert_eq!(
            item_count(&world, OWNER, CRYSTAL) + item_count(&world, OTHER, CRYSTAL),
            10,
            "OfflineDisconnectSameAccount = {same_account}"
        );
        assert_eq!(item_count(&world, OWNER, 57), sold * 100, "and paid");
    }
}

/// One read to a select: a second packet meanwhile asks for nothing, and a
/// list still on its way from before is a list, not the select's answer.
#[test]
fn only_its_own_answer_resumes_a_select() {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    let chars = vec![dummy_char(555, "First"), dummy_char(556, "Second")];
    let mut out = at_lobby(&mut world, 1, chars.clone());
    handle_character_select(&mut world, 1, &slot_body(1));
    handle_character_select(&mut world, 1, &slot_body(0));
    let reads = drain_db(&mut db_rx)
        .into_iter()
        .filter(|c| matches!(c, db::DbCommand::LoadSelectedCharacter { char_id: 556, .. }))
        .count();
    assert_eq!(reads, 1);

    // The late list has lost the first character: 556 is at slot 0 now.
    on_characters_loaded(&mut world, 1, "bob".into(), chars[1..].to_vec(), true);
    assert!(is_pending(&world, 1));
    assert_eq!(drain(&mut out)[0][0], opcodes::CHARACTER_SELECTION_INFO);

    let handler = crate::game_loop::client::lobby::select::on_selected_character_loaded;
    handler(&mut world, 1, 99, Some(chars[1].clone()));
    assert!(is_pending(&world, 1), "somebody else's answer");
    answer_select(&mut world, 1, Some(chars[1].clone()));
    let Some(ClientSession::Entering(s)) = world.clients.get(&1) else {
        panic!("entering");
    };
    assert_eq!(
        s.player().player.object_id,
        556,
        "the one chosen, not the slot"
    );
    handler(&mut world, 1, 1, Some(chars[1].clone()));
    assert!(is_entering(&world, 1), "a repeated answer changes nothing");
}

/// A character that is gone, unreadable, another account's or past its
/// deletion date is not entered from the lobby's copy: the client gets a
/// fresh list and may select again.
#[test]
fn a_failed_read_goes_back_to_the_list() {
    let mut foreign = dummy_char(555, "Hero");
    foreign.account_name = "alice".into();
    let mut expired = dummy_char(555, "Hero");
    expired.delete_time = 1;
    for answer in [None, Some(foreign), Some(expired)] {
        let (mut world, _db_tx, mut db_rx, _link) = test_world();
        let mut out = at_lobby(&mut world, 1, vec![dummy_char(555, "Hero")]);
        handle_character_select(&mut world, 1, &slot_body(0));
        drain_db(&mut db_rx);
        answer_select(&mut world, 1, answer);

        assert!(!is_pending(&world, 1) && !is_entering(&world, 1));
        let cmds = drain_db(&mut db_rx);
        assert_eq!(cmds.len(), 1, "one list, no other select read");
        assert!(matches!(
            cmds[0],
            db::DbCommand::LoadCharacters { client_id: 1, .. }
        ));
        on_characters_loaded(&mut world, 1, "bob".into(), vec![], true);
        let pkts = drain(&mut out);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0][0], opcodes::CHARACTER_SELECTION_INFO);
    }
}

/// A character deleted, or a client gone, while the row is read.
#[test]
fn a_delete_or_a_disconnect_drops_the_select() {
    let handler = crate::game_loop::client::lobby::select::on_selected_character_loaded;
    let (mut world, _db_tx, _db_rx, _link) = test_world();
    let hero = dummy_char(555, "Hero");
    let _out = at_lobby(&mut world, 1, vec![hero.clone()]);
    handle_character_select(&mut world, 1, &slot_body(0));
    handle_character_delete(&mut world, 1, &slot_body(0));
    handler(&mut world, 1, 1, Some(hero.clone()));
    assert!(!is_entering(&world, 1), "deleted");

    let _out = at_lobby(&mut world, 2, vec![hero.clone()]);
    handle_character_select(&mut world, 2, &slot_body(0));
    on_disconnect(&mut world, 2);
    handler(&mut world, 2, 1, Some(hero));
    assert!(world.clients.get(&2).is_none());
    assert_eq!(world.objects.count::<Player>(), 0);
}

/// The ban gate reads the fresh row: one set while the list was open counts.
#[test]
fn a_ban_since_the_list_is_seen() {
    let (mut world, _db_tx, _db_rx, _link) = test_world();
    let mut hero = dummy_char(555, "Hero");
    let mut out = at_lobby(&mut world, 1, vec![hero.clone()]);
    handle_character_select(&mut world, 1, &slot_body(0));
    hero.access_level = -1;
    answer_select(&mut world, 1, Some(hero));
    assert_eq!(out.try_recv().unwrap(), server_packets::server_close());
    assert!(world.clients.get(&1).is_none());
    assert_eq!(world.objects.count::<Player>(), 0, "nobody entered");
}

/// Five crystals for OWNER's bag, from somebody who found them away.
fn deliver_crystals(world: &mut World) {
    let mut parcel = Inventory::default();
    parcel.insert_instance(&world.data.item_data, 0x4100_0000, CRYSTAL, 5, 0, -1);
    delivery::hand_over(world, OWNER, Container::Bag, &parcel);
}

fn crystal_world() -> (World, db::CmdRx) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.item_data = dist::items_owned();
    (world, db_rx)
}

/// Items stored while the character is being read may be missing from the
/// answer. It is read again: entering with the first copy, the next save wiped
/// them.
#[test]
fn a_delivery_during_the_select_reads_the_character_again() {
    let (mut world, mut db_rx) = crystal_world();
    let hero = dummy_char(OWNER, "Owner");
    let _out = at_lobby(&mut world, 1, vec![hero.clone()]);
    handle_character_select(&mut world, 1, &slot_body(0));
    drain_db(&mut db_rx);

    deliver_crystals(&mut world);
    let stored = drain_db(&mut db_rx);
    assert!(matches!(
        &stored[..],
        [db::DbCommand::StoreOfflineItems { owner_id: OWNER, loc: "INVENTORY", items }]
            if items[0].count == 5
    ));
    answer_select(&mut world, 1, Some(hero.clone()));

    assert!(!is_entering(&world, 1), "the first copy is not used");
    assert!(is_pending(&world, 1));
    assert!(matches!(
        &drain_db(&mut db_rx)[..],
        [db::DbCommand::LoadSelectedCharacter { char_id: OWNER, .. }]
    ));
    let mut fresh = hero;
    fresh.items = vec![item_row_at(0x4100_0000, CRYSTAL, 5, "INVENTORY", 0)];
    answer_select(&mut world, 1, Some(fresh));
    handle_enter_world(&mut world, 1);
    assert_eq!(item_count(&world, OWNER, CRYSTAL), 5);
}

/// A delivery to somebody else does not.
#[test]
fn a_delivery_to_another_character_leaves_the_select_alone() {
    let (mut world, _db_rx) = crystal_world();
    let hero = dummy_char(OTHER, "Other");
    let _out = at_lobby(&mut world, 1, vec![hero.clone()]);
    handle_character_select(&mut world, 1, &slot_body(0));
    deliver_crystals(&mut world);
    answer_select(&mut world, 1, Some(hero));
    assert!(is_entering(&world, 1));
}

/// Items stored while the client loads the world, before its `EnterWorld`, go
/// into the waiting character: it is saved from what it holds, whether it
/// enters or its client drops.
#[test]
fn a_delivery_before_enter_world_is_kept() {
    let (mut world, mut db_rx) = crystal_world();
    let _out = entering_player(&mut world, 1, OWNER, 0, 0, 0);
    deliver_crystals(&mut world);
    handle_enter_world(&mut world, 1);
    assert_eq!(item_count(&world, OWNER, CRYSTAL), 5);

    let _out = entering_player(&mut world, 2, OTHER, 0, 0, 0);
    let mut parcel = Inventory::default();
    parcel.insert_instance(&world.data.item_data, 0x4100_0001, CRYSTAL, 7, 0, -1);
    delivery::hand_over(&mut world, OTHER, Container::Warehouse, &parcel);
    drain_db(&mut db_rx);
    on_disconnect(&mut world, 2);
    let saved = drain_db(&mut db_rx).into_iter().find_map(|c| match c {
        db::DbCommand::StorePlayer { save } if save.base.object_id == OTHER => Some(save.items),
        _ => None,
    });
    let row = saved
        .expect("saved")
        .into_iter()
        .find(|r| r.item_id == CRYSTAL);
    let row = row.expect("the delivery is in the save");
    assert_eq!((row.count, row.loc.as_str()), (7, "WAREHOUSE"));
}
