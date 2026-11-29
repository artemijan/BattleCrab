//! The surveillance list (`ExRequestUserWatcherTargetList`, `…Add`,
//! `…Delete`).

use super::*;
use crate::db::DbCommand;
use crate::game_loop::social::surveillance;
use crate::model::components::social::Surveillance;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::sm_ids;

const ME: i32 = 100;
const HIM: i32 = 200;
const LIST: i16 = 0x2A4;

type Setup = (
    World,
    UnboundedReceiver<bytes::Bytes>,
    crate::db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
);

fn setup() -> Setup {
    let (mut world, _tx, db, _l) = test_world();
    let me = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let him = ingame_player(&mut world, 2, HIM, 100, 0, 0);
    set_level_class(&mut world, HIM, 61, 88);
    for oid in [ME, HIM] {
        crate::game_loop::mail::on_character_created(&mut world, &format!("P{oid}"), oid);
    }
    (world, me, db, him)
}

fn name_body(name: &str) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_sized_string(name);
    w.write_i32(0);
    w.into_bytes()
}

fn add(world: &mut World, name: &str) {
    on_packet(
        world,
        1,
        ex_packet(exop::EX_USER_WATCHER_ADD, &name_body(name)),
    );
}

fn list(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Surveillance>(&ME)
        .unwrap()
        .0
        .clone()
}

/// Adding an online character: the message with the typed name, the list
/// with their level and class, an empty `RelationChanged` and the row.
#[test]
fn adding_an_online_character_lists_them() {
    let (mut world, mut rx, mut db, _h) = setup();
    drain(&mut rx);
    drain_db(&mut db);
    add(&mut world, "p200");
    assert_eq!(list(&world), vec![HIM]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_VE_ADDED_C1_TO_YOUR_SURVEILLANCE_LIST
    ));
    let pkt = out.iter().find(|p| is_ex(p, LIST)).unwrap();
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_sized_string().as_deref(), Some("P200"));
    assert_eq!(r.read_i32(), Some(0));
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_u8()),
        (Some(61), Some(88), Some(1))
    );
    assert!(out.iter().any(|p| p.as_slice() == [0xCE, 0x04, 0x00, 0x00]));
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        DbCommand::InsertSurveillance {
            char_id: ME,
            target_id: HIM
        }
    )));
}

/// The refusals: unknown, self, already there, full.
#[test]
fn adding_refuses_unknown_self_duplicate_and_full() {
    let (mut world, mut rx, _db, _h) = setup();
    add(&mut world, "nobody");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_CHARACTER_DOES_NOT_EXIST
    ));
    add(&mut world, "P100");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_ADD_YOURSELF_TO_YOUR_SURVEILLANCE_LIST
    ));
    add(&mut world, "P200");
    drain(&mut rx);
    add(&mut world, "P200");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_CHARACTER_IS_ALREADY_IN_YOUR_SURVEILLANCE_LIST
    ));
    for i in 0..9 {
        crate::game_loop::mail::on_character_created(&mut world, &format!("X{i}"), 5000 + i);
        add(&mut world, &format!("X{i}"));
    }
    assert_eq!(list(&world).len(), 10);
    crate::game_loop::mail::on_character_created(&mut world, "Y", 6000);
    drain(&mut rx);
    add(&mut world, "Y");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::MAXIMUM_NUMBER_OF_PEOPLE_ADDED_YOU_CANNOT_ADD_MORE
    ));
}

/// Removing: a name not on the list gets the friend-list message; one on
/// it goes, with its row.
#[test]
fn removing_takes_the_name_off() {
    let (mut world, mut rx, mut db, _h) = setup();
    let del = |w: &mut World, n: &str| {
        on_packet(w, 1, ex_packet(exop::EX_USER_WATCHER_DELETE, &name_body(n)));
    };
    del(&mut world, "P200");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_IS_NOT_ON_YOUR_FRIEND_LIST
    ));
    add(&mut world, "P200");
    drain(&mut rx);
    drain_db(&mut db);
    del(&mut world, "P200");
    assert!(list(&world).is_empty());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_VE_REMOVED_C1_FROM_YOUR_SURVEILLANCE_LIST
    ));
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        DbCommand::DeleteSurveillance {
            char_id: ME,
            target_id: HIM
        }
    )));
}

/// An offline character shows the table's name, level and class; the
/// window follows hash order, not the order of adding.
#[test]
fn the_list_shows_offline_rows_in_hash_order() {
    let (mut world, mut rx, _db, _h) = setup();
    crate::game_loop::mail::set_char_info(&mut world, 100_004, "Far", 77, 99);
    crate::game_loop::mail::on_character_created(&mut world, "Far", 100_004);
    // 100004's bucket is 4, 200's is 8: shown 100004 first though added last.
    add(&mut world, "P200");
    add(&mut world, "Far");
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_USER_WATCHER_TARGET_LIST, &[]),
    );
    let pkt = find_ex_opcode(&mut rx, LIST).unwrap();
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32(), Some(2));
    assert_eq!(r.read_sized_string().as_deref(), Some("Far"));
    r.read_i32();
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_u8()),
        (Some(77), Some(99), Some(0))
    );
    assert_eq!(r.read_sized_string().as_deref(), Some("P200"));
}

/// The watched player's logout tells the watcher; the relation bit shows
/// while watched, written as Java's unsigned long bit.
#[test]
fn logout_tells_the_watcher_and_the_relation_has_the_bit() {
    let (mut world, mut rx, _db, _h) = setup();
    add(&mut world, "P200");
    let rel = crate::game_loop::character::player_info::relation_to(&world, HIM, ME);
    assert_ne!(rel & surveillance::RELATION_SURVEILLANCE, 0);
    let rel_back = crate::game_loop::character::player_info::relation_to(&world, ME, HIM);
    assert_eq!(rel_back & surveillance::RELATION_SURVEILLANCE, 0);
    let pkt = crate::network::server_packets::relation_changed(HIM, rel, false, 0, 0);
    assert_eq!(
        i64::from_le_bytes(pkt[6..14].try_into().unwrap()),
        i64::from(rel as u32)
    );
    assert!(i64::from_le_bytes(pkt[6..14].try_into().unwrap()) >= 2_147_483_648);
    drain(&mut rx);
    surveillance::on_logout(&mut world, HIM);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::C1_FROM_YOUR_SURVEILLANCE_LIST_IS_OFFLINE
    ));
    assert!(out.iter().any(|p| is_ex(p, 0x2A5)));
}
