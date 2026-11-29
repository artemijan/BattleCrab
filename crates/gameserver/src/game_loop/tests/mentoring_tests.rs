//! Mentoring (`clientpackets/mentoring`), as Essence runs it with
//! `ConfirmMenteeAdd.validate` returning `false`.

use super::*;
use crate::game_loop::helpers;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

fn sm_id(pkt: &[u8]) -> i16 {
    i16::from_le_bytes(pkt[1..3].try_into().unwrap())
}

fn sms(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<i16> {
    drain(rx)
        .iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .map(|p| sm_id(p))
        .collect()
}

fn confirm(confirmed: i32, mentor: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(confirmed);
    w.write_string(mentor);
    w.into_bytes()
}

fn two_players() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _tx, _db, _l) = test_world();
    let mut mentee = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let mut mentor = ingame_player(&mut world, 2, 200, 0, 0, 0);
    drain(&mut mentee);
    drain(&mut mentor);
    (world, mentee, mentor)
}

/// **Declining an offer tells both sides; accepting does nothing.**
#[test]
fn declining_tells_both_and_accepting_does_nothing() {
    let (mut world, mut mentee, mut mentor) = two_players();
    let mentor_name = helpers::player_name_or_empty(&world, 200);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_MENTOR_ADD, &confirm(0, &mentor_name)),
    );
    assert_eq!(
        sms(&mut mentee),
        [sm_ids::YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER]
    );
    assert_eq!(
        sms(&mut mentor),
        [sm_ids::S1_HAS_DECLINED_BECOMING_YOUR_MENTEE]
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_MENTOR_ADD, &confirm(1, &mentor_name)),
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_MENTOR_ADD, &confirm(0, "Nobody")),
    );
    assert!(drain(&mut mentee).is_empty());
    assert!(drain(&mut mentor).is_empty());
}

/// **The mentor list is empty, and an offer or a cancel does nothing.**
#[test]
fn the_mentor_list_is_empty() {
    let (mut world, mut mentee, mut mentor) = two_players();
    let mentor_name = helpers::player_name_or_empty(&world, 200);
    let mut name = PacketWriter::new();
    name.write_string(&mentor_name);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_MENTOR_ADD, &name.into_bytes()),
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_MENTOR_CANCEL, &confirm(1, &mentor_name)),
    );
    assert!(drain(&mut mentee).is_empty());
    assert!(drain(&mut mentor).is_empty());
    on_packet(&mut world, 1, ex_packet(exop::EX_MENTOR_LIST, &[]));
    let pkt = find_ex_opcode(&mut mentee, opcodes::EX_MENTOR_LIST).unwrap();
    assert_eq!(&pkt[3..], &[0u8; 12]);
}

/// **The waiting list is 1 and no candidates.**
#[test]
fn the_waiting_list_is_empty() {
    let (mut world, mut mentee, _mentor) = two_players();
    let mut body = Vec::new();
    for v in [1i32, 1, 85] {
        body.extend(v.to_le_bytes());
    }
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_MENTEE_WAITING_LIST, &body),
    );
    let pkt = find_ex_opcode(&mut mentee, opcodes::EX_MENTEE_WAITING_LIST).unwrap();
    assert_eq!(&pkt[3..7], &1i32.to_le_bytes());
    assert_eq!(&pkt[7..], &[0u8; 8]);
}
