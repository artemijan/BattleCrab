//! The PK penalty list (`RequestExPkPenaltyList`,
//! `RequestExPkPenaltyListOnlyLoc`).

use super::*;
use crate::game_loop::character::{pk_penalty, prison};
use crate::model::Player;
use crate::network::client_packets::ex_opcodes as exop;

const P: i32 = 100;
const LIST: i16 = 0x27E;
const ONLY_LOC: i16 = 0x27F;
const NOW: i64 = 1_700_000_123_456;

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.forced_now_millis = Some(NOW);
    let rx = ingame_player(&mut world, 1, P, 10, 20, 30);
    set_level_class(&mut world, P, 52, 2);
    (world, rx)
}

fn set_pk(world: &mut World, oid: i32, pk: i32, rep: i32) {
    let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
    p.pk_kills = pk;
    p.reputation = rep;
}

fn i32_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

/// Java's int cast comes before the division.
#[test]
fn the_list_time_cuts_the_millis_to_an_int_first() {
    assert_eq!(pk_penalty::java_pk_time(NOW), (NOW as i32) / 1000);
    assert_ne!(pk_penalty::java_pk_time(NOW), (NOW / 1000) as i32);
}

/// Above the minimum the character joins, but with `PkPenaltyList` off
/// (the dist) the window lists nobody; the time still moved.
#[test]
fn with_the_list_off_the_window_is_empty() {
    let (mut world, mut rx) = setup();
    set_pk(&mut world, P, 9, -100);
    pk_penalty::on_pk_kills_set(&mut world, P);
    assert!(world.pk_players.is_empty());
    set_pk(&mut world, P, 10, -100);
    pk_penalty::on_pk_kills_set(&mut world, P);
    assert_eq!(world.pk_players, vec![P]);
    on_packet(&mut world, 1, ex_packet(exop::EX_PK_PENALTY_LIST, &[]));
    let pkt = find_ex_opcode(&mut rx, LIST).unwrap();
    assert_eq!(i32_at(&pkt, 3), pk_penalty::java_pk_time(NOW));
    assert_eq!(i32_at(&pkt, 7), 0);
}

/// With the list on: the padded name, level and class; the location window
/// gives x, y, z.
#[test]
fn with_the_list_on_both_windows_list_the_pk() {
    let (mut world, mut rx) = setup();
    world.cfg.feature.pk_penalty_list = true;
    set_pk(&mut world, P, 12, -100);
    pk_penalty::on_pk_kills_set(&mut world, P);
    on_packet(&mut world, 1, ex_packet(exop::EX_PK_PENALTY_LIST, &[]));
    let pkt = find_ex_opcode(&mut rx, LIST).unwrap();
    assert_eq!(i32_at(&pkt, 7), 1);
    assert_eq!(i32_at(&pkt, 11), P);
    let name = world
        .objects
        .get_component::<Player>(&P)
        .unwrap()
        .name
        .clone();
    let padded = format!("{name:<23}");
    let mut at = 15;
    for c in padded.encode_utf16() {
        assert_eq!(u16::from_le_bytes([pkt[at], pkt[at + 1]]), c);
        at += 2;
    }
    assert_eq!(&pkt[at..at + 2], &[0, 0]);
    assert_eq!(i32_at(&pkt, at + 2), 52);
    assert_eq!(i32_at(&pkt, at + 6), 2);

    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PK_PENALTY_LIST_ONLY_LOC, &[]),
    );
    let pkt = find_ex_opcode(&mut rx, ONLY_LOC).unwrap();
    assert_eq!(i32_at(&pkt, 7), 1);
    assert_eq!(
        [
            i32_at(&pkt, 11),
            i32_at(&pkt, 15),
            i32_at(&pkt, 19),
            i32_at(&pkt, 23)
        ],
        [P, 10, 20, 30]
    );
}

/// A reputation change to 0 or more takes the character off and stamps the
/// time; an unchanged value does nothing.
#[test]
fn clearing_the_reputation_takes_the_pk_off() {
    let (mut world, _rx) = setup();
    set_pk(&mut world, P, 12, -100);
    pk_penalty::on_pk_kills_set(&mut world, P);
    world.last_pk_time = 0;
    prison::set_reputation(&mut world, P, -100);
    assert_eq!((world.pk_players.len(), world.last_pk_time), (1, 0));
    prison::set_reputation(&mut world, P, -50);
    assert_eq!((world.pk_players.len(), world.last_pk_time), (1, 0));
    prison::set_reputation(&mut world, P, 0);
    assert!(world.pk_players.is_empty());
    assert_eq!(world.last_pk_time, pk_penalty::java_pk_time(NOW));
}

/// Past 29 a newcomer only gets in over someone with fewer PKs, and that
/// one is pushed out.
#[test]
fn a_full_list_takes_only_a_bigger_pk() {
    let (mut world, _rx) = setup();
    for i in 0..30 {
        let oid = 1000 + i;
        let _ = ingame_player(&mut world, 10 + i as u32, oid, 0, 0, 0);
        set_pk(&mut world, oid, 20 + i, -1);
        pk_penalty::on_pk_kills_set(&mut world, oid);
    }
    assert_eq!(world.pk_players.len(), 30);
    set_pk(&mut world, P, 20, -1);
    pk_penalty::on_pk_kills_set(&mut world, P);
    assert!(!world.pk_players.contains(&P));
    set_pk(&mut world, P, 21, -1);
    pk_penalty::on_pk_kills_set(&mut world, P);
    assert!(world.pk_players.contains(&P));
    assert!(!world.pk_players.contains(&1000));
    assert_eq!(world.pk_players.len(), 30);
}

/// The login adds a PK above the minimum; the logout drops one only with a
/// negative reputation.
#[test]
fn login_adds_and_logout_drops_a_negative_pk() {
    let (mut world, _rx) = setup();
    set_pk(&mut world, P, 12, 10);
    pk_penalty::on_enter_world(&mut world, P);
    assert_eq!(world.pk_players, vec![P]);
    pk_penalty::on_logout(&mut world, P);
    assert_eq!(world.pk_players, vec![P]);
    set_pk(&mut world, P, 12, -10);
    pk_penalty::on_logout(&mut world, P);
    assert!(world.pk_players.is_empty());
}
