//! Friend, duel, command channel, party room and trade requests share one slot
//! on the character they are made to (Java `_activeRequester`). Each is taken by
//! its own answer packet and by no other.

use super::*;
use crate::game_loop::character::requests;
use data::model::components::commerce::Trade;
use data::model::components::social::TransactionKind;
use network::client_packets::{ex_opcodes as exop, opcodes as cop};

const ASKED: i32 = 9820;
const ASKING: i32 = 9821;

const KINDS: [TransactionKind; 6] = [
    TransactionKind::Trade,
    TransactionKind::Friend,
    TransactionKind::Duel,
    TransactionKind::PartyDuel,
    TransactionKind::CommandChannel,
    TransactionKind::PartyRoom,
];

/// The packet that answers a request of `kind`.
fn answer(kind: TransactionKind, response: i32) -> Vec<u8> {
    let duel = |party: i32| {
        let mut w = PacketWriter::new();
        w.write_i32(party);
        w.write_i32(0);
        w.write_i32(response);
        ex_packet(exop::REQUEST_DUEL_ANSWER_START, &w.into_bytes())
    };
    match kind {
        TransactionKind::Trade => [vec![cop::ANSWER_TRADE_REQUEST], int_body(response)].concat(),
        TransactionKind::Friend => [
            vec![cop::REQUEST_ANSWER_FRIEND_INVITE, 0],
            int_body(response),
        ]
        .concat(),
        TransactionKind::Duel => duel(0),
        TransactionKind::PartyDuel => duel(1),
        TransactionKind::CommandChannel => {
            ex_packet(exop::REQUEST_EX_ACCEPT_JOIN_MPCC, &int_body(response))
        }
        TransactionKind::PartyRoom => ex_packet(exop::ANSWER_JOIN_PARTY_ROOM, &int_body(response)),
    }
}

/// ASKED (client 1) has a request of `kind` from ASKING (client 2) waiting.
fn asked(kind: TransactionKind) -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, ..) = admin_world();
    let mut a = ingame_player_access(&mut world, 1, ASKED, 0);
    let mut b = ingame_player_access(&mut world, 2, ASKING, 0);
    requests::on_transaction_request(&mut world, ASKING, ASKED, kind);
    drain(&mut a);
    drain(&mut b);
    (world, [a, b])
}

/// Before the fix every accept here took the request, whatever it was for.
#[test]
fn a_request_is_not_answered_by_the_packet_of_another_kind() {
    for pending in KINDS {
        for other in KINDS.into_iter().filter(|k| *k != pending) {
            for response in [1, 0] {
                let (mut world, [_a, mut b]) = asked(pending);

                on_packet(&mut world, 1, answer(other, response));

                let case = format!("{pending:?} answered as {other:?} with {response}");
                assert!(drain(&mut b).is_empty(), "the asker hears nothing: {case}");
                assert_eq!(
                    requests::active_requester(&mut world, ASKED),
                    Some(ASKING),
                    "still waits: {case}"
                );
                for oid in [ASKED, ASKING] {
                    assert!(!world.objects.has_component::<Trade>(&oid), "{case}");
                    let friends = world.objects.get_component::<Friends>(&oid);
                    assert!(friends.is_none_or(|f| f.0.is_empty()), "{case}");
                }
            }
        }
    }
}

/// A wrong answer in between takes nothing away from the right one.
#[test]
fn a_request_is_answered_by_its_own_packet() {
    for (i, pending) in KINDS.into_iter().enumerate() {
        let (mut world, [_a, mut b]) = asked(pending);
        // Not the neighbour: the two duel answers share a packet.
        on_packet(&mut world, 1, answer(KINDS[(i + 2) % KINDS.len()], 1));
        world.tick += 20;

        on_packet(&mut world, 1, answer(pending, 0));

        assert_eq!(
            requests::active_requester(&mut world, ASKED),
            None,
            "{pending:?} declined"
        );
        assert!(!drain(&mut b).is_empty(), "{pending:?}: the asker is told");
        assert!(requests::is_request_expired(&world, ASKING), "{pending:?}");
    }
}

/// The friend invite end to end, after an attempt to make a trade of it.
#[test]
fn an_invite_is_still_accepted_after_a_wrong_answer() {
    let (mut world, _rx) = asked(TransactionKind::Friend);
    on_packet(&mut world, 1, answer(TransactionKind::Trade, 1));

    on_packet(&mut world, 1, answer(TransactionKind::Friend, 1));

    for (oid, friend) in [(ASKED, ASKING), (ASKING, ASKED)] {
        let friends = world.objects.get_component::<Friends>(&oid).unwrap();
        assert!(friends.0.iter().any(|f| f.char_id == friend));
    }
}
