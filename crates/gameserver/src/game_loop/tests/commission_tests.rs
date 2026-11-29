//! The commission requests, with no commission manager in the dist.

use super::*;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

fn closes(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_CLOSE_COMMISSION))
        .count()
}

fn register_body(duration: i32, discount: i16) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_string("Sword");
    w.write_i64(100);
    w.write_i64(1);
    w.write_i32(duration);
    w.write_i16(discount);
    w.into_bytes()
}

/// **Every request but the cancel closes the window.**
#[test]
fn the_requests_close_the_commission_window() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut rx);
    let mut search = PacketWriter::new();
    for v in [1, 2, 0, 0] {
        search.write_i32(v);
    }
    search.write_string("");
    let requests: [(u16, Vec<u8>); 8] = [
        (exop::EX_REQUEST_COMMISSION_ITEM_LIST, vec![]),
        (
            exop::EX_REQUEST_COMMISSION_INFO,
            5i32.to_le_bytes().to_vec(),
        ),
        (exop::EX_REQUEST_COMMISSION_REGISTER, register_body(0, 0)),
        (
            exop::EX_REQUEST_COMMISSION_DELETE,
            7i64.to_le_bytes().to_vec(),
        ),
        (exop::EX_REQUEST_COMMISSION_SEARCH, search.into_bytes()),
        (
            exop::EX_REQUEST_COMMISSION_BUY_INFO,
            7i64.to_le_bytes().to_vec(),
        ),
        (
            exop::EX_REQUEST_COMMISSION_BUY_ITEM,
            7i64.to_le_bytes().to_vec(),
        ),
        (exop::EX_REQUEST_COMMISSION_REGISTERED_ITEM, vec![]),
    ];
    for (sub, body) in requests {
        on_packet(&mut world, 1, ex_packet(sub, &body));
        assert_eq!(closes(&mut rx), 1, "request {sub:#x}");
    }
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_COMMISSION_CANCEL, &[]),
    );
    assert!(drain(&mut rx).is_empty());
}

/// **A register with a bad type, or without its voucher or extension,
/// returns before the window check.**
#[test]
fn a_bad_register_returns_before_closing() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut rx);
    for (duration, discount) in [(0, 3), (0, 1), (0, 2), (6, 0), (4, 0), (5, 0)] {
        on_packet(
            &mut world,
            1,
            ex_packet(
                exop::EX_REQUEST_COMMISSION_REGISTER,
                &register_body(duration, discount),
            ),
        );
        assert_eq!(
            closes(&mut rx),
            0,
            "duration {duration}, discount {discount}"
        );
    }
}

/// **A short body is dropped.**
#[test]
fn a_short_body_is_dropped() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_COMMISSION_BUY_ITEM, &[1, 2, 3]),
    );
    assert_eq!(closes(&mut rx), 0);
}
