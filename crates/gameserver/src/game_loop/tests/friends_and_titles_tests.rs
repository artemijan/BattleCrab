//! R12's social requests: friend memos and details, the mail contact list,
//! the title color item, hero words and the matching-room history.

use super::*;
use crate::model::components::social::{Contacts, FriendMemos};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::sm_ids;

const A: i32 = 7951;
const B: i32 = 7952;
const OFFLINE: i32 = 7953;
const COLOR_TITLE: i32 = 13021;

fn world_of_two() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut db_rx, _l) = quest_test_world();
    world.cfg.general.allow_mail = true;
    let mut a = ingame_player(&mut world, 1, A, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, B, 0, 0, 0);
    for (name, id) in [("p7951", A), ("p7952", B), ("offline", OFFLINE)] {
        world.char_ids_by_name.insert(name.into(), id);
    }
    drain(&mut a);
    drain(&mut b);
    drain_db(&mut db_rx);
    (world, db_rx, a, b)
}

fn names(parts: &[&str]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    for p in parts {
        w.write_string(p);
    }
    w.into_bytes()
}

#[test]
fn a_memo_is_filtered_stored_and_shown() {
    let (mut world, mut db, mut a_rx, _b) = world_of_two();
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::REQUEST_UPDATE_FRIEND_MEMO,
            &names(&["P7952", "met <b>here</b>"]),
        ),
    );
    let memo = world.objects.get_component::<FriendMemos>(&A).unwrap().0[&B].clone();
    assert_eq!(memo, "met here");
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateFriendMemo { char_id: A, friend_id: B, memo } if memo == "met here"
    )));
    let out = drain(&mut a_rx);
    let detail = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FRIEND_DETAIL_INFO))
        .expect("detail");
    assert!(contains_utf16(detail, "met here"));
}

#[test]
fn a_memo_over_fifty_is_ignored() {
    let (mut world, mut db, _a, _b) = world_of_two();
    let long = "x".repeat(51);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_UPDATE_FRIEND_MEMO, &names(&["P7952", &long])),
    );
    assert!(
        !world
            .objects
            .get_component::<FriendMemos>(&A)
            .unwrap()
            .0
            .contains_key(&B)
    );
    assert!(
        !drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateFriendMemo { .. }))
    );
}

#[test]
fn a_bypass_memo_is_dropped() {
    assert_eq!(FriendMemos::filter("<a action=\"bypass -h x\">hi</a>"), "");
    assert_eq!(FriendMemos::filter("a < b"), "a < b");
}

#[test]
fn an_offline_detail_goes_through_the_db() {
    let (mut world, mut db, mut a_rx, _b) = world_of_two();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_FRIEND_DETAIL_INFO, &names(&["offline"])),
    );
    assert!(drain(&mut a_rx).is_empty());
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::LoadCharDetail {
            char_id: OFFLINE,
            ..
        }
    )));
    crate::game_loop::social::friends::on_char_detail_loaded(
        &mut world,
        1,
        "offline".into(),
        Some(db::CharDetailRow {
            char_id: OFFLINE,
            level: 40,
            class_id: 0,
            clan_id: 0,
            create_date: "2026-03-04".into(),
            last_access: 0,
        }),
    );
    assert!(
        drain(&mut a_rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_FRIEND_DETAIL_INFO))
    );
}

#[test]
fn contacts_add_refuse_and_delete() {
    let (mut world, mut db, mut a_rx, _b) = world_of_two();
    let add = |world: &mut World, name: &str| {
        on_packet(
            world,
            1,
            ex_packet(
                exop::REQUEST_EX_ADD_CONTACT_TO_CONTACT_LIST,
                &names(&[name]),
            ),
        )
    };
    add(&mut world, "P7952");
    assert_eq!(
        world.objects.get_component::<Contacts>(&A).unwrap().0,
        vec!["P7952".to_string()]
    );
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreContact {
            char_id: A,
            contact_id: B
        }
    )));
    drain(&mut a_rx);
    add(&mut world, "P7952");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_NAME_ALREADY_EXISTS_ON_THE_ADDED_LIST
    ));
    add(&mut world, "P7951");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_ADD_YOUR_OWN_NAME
    ));
    add(&mut world, "Ghost");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_NAME_S1_DOESN_T_EXIST_PLEASE_TRY_ANOTHER_NAME
    ));
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::REQUEST_EX_DELETE_CONTACT_FROM_CONTACT_LIST,
            &names(&["P7952"]),
        ),
    );
    assert!(
        world
            .objects
            .get_component::<Contacts>(&A)
            .unwrap()
            .0
            .is_empty()
    );
}

#[test]
fn contacts_need_mail() {
    let (mut world, _db, mut a_rx, _b) = world_of_two();
    world.cfg.general.allow_mail = false;
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_EX_SHOW_CONTACT_LIST, &[]),
    );
    assert!(drain(&mut a_rx).is_empty());
}

#[test]
fn the_color_title_item_buys_a_title() {
    let (mut world, _db, mut a_rx, _b) = world_of_two();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    inventory::add_inventory_item(&mut world, A, COLOR_TITLE, 1).unwrap();
    drain(&mut a_rx);
    let mut w = PacketWriter::new();
    w.write_i32(2);
    w.write_string("Brave");
    w.write_i32(COLOR_TITLE);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_CHANGE_NICKNAME_COLOR, &w.into_bytes()),
    );
    let p = world.objects.get_component::<Player>(&A).unwrap();
    assert_eq!((p.title.as_str(), p.title_color), ("Brave", 0x97F8FC));
    assert_eq!(count_of_item(&world, A, COLOR_TITLE), 0);

    on_packet(&mut world, 1, ex_packet(exop::REQUEST_RESET_NICKNAME, &[]));
    let p = world.objects.get_component::<Player>(&A).unwrap();
    assert_eq!((p.title.as_str(), p.title_color), ("", 0xFFFF77));
    assert!(has_opcode(
        &drain(&mut a_rx),
        server_packets::opcodes::NICK_NAME_CHANGED
    ));
}

#[test]
fn no_item_no_title() {
    let (mut world, _db, _a, _b) = world_of_two();
    world.data.item_data = dist::items_owned();
    let mut w = PacketWriter::new();
    w.write_i32(2);
    w.write_string("Brave");
    w.write_i32(COLOR_TITLE);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_CHANGE_NICKNAME_COLOR, &w.into_bytes()),
    );
    assert_eq!(world.objects.get_component::<Player>(&A).unwrap().title, "");
}

#[test]
fn only_a_hero_writes_hero_words() {
    let (mut world, mut db, _a, _b) = world_of_two();
    let words = names(&["For glory"]);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_WRITE_HERO_WORDS, &words),
    );
    assert!(
        !drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateHeroMessage { .. }))
    );
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .is_hero = true;
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_WRITE_HERO_WORDS, &words),
    );
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateHeroMessage { char_id: A, message } if message == "For glory"
    )));
}

#[test]
fn matching_history_keeps_the_newest_hundred() {
    let (mut world, _db, mut a_rx, _b) = world_of_two();
    for i in 0..101 {
        world
            .matching_rooms
            .add_history(format!("Room {i}"), "Lead".into());
    }
    assert_eq!(world.matching_rooms.history.len(), 100);
    assert_eq!(world.matching_rooms.history.front().unwrap().0, "Room 1");
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_PARTY_MATCHING_HISTORY, &[]),
    );
    let out = drain(&mut a_rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PARTY_MATCHING_ROOM_HISTORY))
        .expect("history");
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 100);
}
