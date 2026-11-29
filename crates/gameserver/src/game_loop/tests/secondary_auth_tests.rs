//! The second password (`SecondaryPasswordAuth` and its requests).

use super::*;
use crate::game_loop::client::secondary_auth::{self, SecondaryAuth};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

fn ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect()
}

fn find(rx: &mut UnboundedReceiver<bytes::Bytes>, sub: i16) -> Vec<Vec<u8>> {
    drain(rx).into_iter().filter(|p| is_ex(p, sub)).collect()
}

fn string_body(prefix: &[u8], strings: &[&str]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    for &b in prefix {
        w.write_u8(b);
    }
    for s in strings {
        w.write_string(s);
    }
    w.into_bytes()
}

/// A world with the setting on and client 1 holding `state`.
fn enabled(
    state: SecondaryAuth,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, _tx, db, link) = test_world();
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world.data.secondary_auth.enabled = true;
    world.data.secondary_auth.max_attempts = 3;
    world
        .data
        .secondary_auth
        .forbidden_passwords
        .insert("123456".into());
    world.secondary_auth.insert(1, state);
    (world, rx, db, link)
}

fn with_password(p: &str) -> SecondaryAuth {
    SecondaryAuth {
        password: Some(commons::crypt::hash_password(p)),
        ..Default::default()
    }
}

/// **Off, the check answers OK and the others return.**
#[test]
fn off_the_check_is_ok() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_2ND_PASSWORD_CHECK, &[]));
    let check = find(&mut rx, opcodes::EX_2ND_PASSWORD_CHECK);
    assert_eq!(ints(&check[0]), [sp_ok(), 0]);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_VERIFY, &string_body(&[], &["192837"])),
    );
    assert!(drain(&mut rx).is_empty());
    assert!(!secondary_auth::blocks_character_select(&world, 1));
}

fn sp_ok() -> i32 {
    server_packets::PASSWORD_CHECK_OK
}

/// **On without a password, the check asks for a new one; a forbidden one
/// is a wrong pattern and a good one is saved.**
#[test]
fn a_first_password_is_saved() {
    let (mut world, mut rx, mut db, _l) = enabled(SecondaryAuth::default());
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_2ND_PASSWORD_CHECK, &[]));
    let check = find(&mut rx, opcodes::EX_2ND_PASSWORD_CHECK);
    assert_eq!(ints(&check[0])[0], server_packets::PASSWORD_CHECK_NEW);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_REQ, &string_body(&[0], &["123456"])),
    );
    let ack = find(&mut rx, opcodes::EX_2ND_PASSWORD_ACK);
    assert_eq!(ack[0][3..], [0, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert!(world.secondary_auth[&1].password.is_none());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_REQ, &string_body(&[0], &["192837"])),
    );
    let ack = find(&mut rx, opcodes::EX_2ND_PASSWORD_ACK);
    assert_eq!(ack[0][3..], [0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let hash = commons::crypt::hash_password("192837");
    assert_eq!(
        world.secondary_auth[&1].password.as_deref(),
        Some(hash.as_str())
    );
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreAccountVar { var, value, .. } if var == "secauth_pwd" && *value == hash
    )));
}

/// **A wrong password counts; the right one verifies and opens the
/// select.**
#[test]
fn verifying_opens_the_select() {
    let (mut world, mut rx, _db, _l) = enabled(with_password("192837"));
    drain(&mut rx);
    assert!(secondary_auth::blocks_character_select(&world, 1));
    let check = find(&mut rx, opcodes::EX_2ND_PASSWORD_CHECK);
    assert_eq!(ints(&check[0])[0], server_packets::PASSWORD_CHECK_PROMPT);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_VERIFY, &string_body(&[], &["000000"])),
    );
    let verify = find(&mut rx, opcodes::EX_2ND_PASSWORD_VERIFY);
    assert_eq!(ints(&verify[0]), [server_packets::PASSWORD_VERIFY_WRONG, 1]);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_VERIFY, &string_body(&[], &["192837"])),
    );
    let verify = find(&mut rx, opcodes::EX_2ND_PASSWORD_VERIFY);
    assert_eq!(ints(&verify[0]), [server_packets::PASSWORD_VERIFY_OK, 1]);
    assert!(!secondary_auth::blocks_character_select(&world, 1));
}

/// **At the limit the login server bans the account and the client
/// closes.**
#[test]
fn the_attempt_limit_bans() {
    let (mut world, _rx, _db, mut link) = enabled(SecondaryAuth {
        wrong_attempts: 2,
        ..with_password("192837")
    });
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_VERIFY, &string_body(&[], &["000000"])),
    );
    let cmds = drain_rx(&mut link);
    assert!(cmds.iter().any(|c| matches!(
        c,
        LoginLinkCommand::TempBan { expires_at, .. } if *expires_at > world.now_millis()
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        LoginLinkCommand::SendMail { mail_id, .. } if mail_id == "SATempBan"
    )));
    assert!(world.clients.get(&1).is_none());
}

/// **A change needs the old password and must be verified again.**
#[test]
fn a_change_needs_the_old_password() {
    let (mut world, mut rx, _db, _l) = enabled(SecondaryAuth {
        authed: true,
        ..with_password("192837")
    });
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_2ND_PASSWORD_REQ,
            &string_body(&[2], &["192837", "246813"]),
        ),
    );
    let ack = find(&mut rx, opcodes::EX_2ND_PASSWORD_ACK);
    assert_eq!(ack[0][3], 2);
    let state = &world.secondary_auth[&1];
    assert!(!state.authed);
    assert_eq!(
        state.password.as_deref(),
        Some(commons::crypt::hash_password("246813").as_str())
    );
}

/// **A first-password request with a password set does nothing.**
#[test]
fn a_first_password_request_with_one_set_does_nothing() {
    let (mut world, _rx, _db, _l) = enabled(with_password("192837"));
    // `_changePass == 0 && !passwordExist()` is false, so nothing is saved.
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_2ND_PASSWORD_REQ, &string_body(&[0], &["246813"])),
    );
    assert!(world.clients.get(&1).is_some());
}
