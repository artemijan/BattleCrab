//! The pledge V2 clan announcement (ex 0x14B / 0x14C).

use super::*;
use crate::network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;

fn sized(s: &str, show: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_sized_string(s);
    w.write_u8(show);
    w.into_bytes()
}

/// Set stores the notice and flag (row and memory) and answers the level
/// panel; read answers the panel, then the notice. Only the leader may set
/// it (F12): another member gets SM 794 and changes nothing.
#[test]
fn announce_set_and_read() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, CLAN, &[3001, 3002]);
    drain_db(&mut db_rx);

    on_packet(
        &mut world,
        2,
        ex_packet(exop::EX_PLEDGE_ANNOUNCE_SET, &sized("hijack", 1)),
    );
    assert!(has_system_message(
        &drain(&mut b),
        server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
    ));
    assert!(!world.clan_notices.contains_key(&CLAN));
    assert!(drain_db(&mut db_rx).is_empty());

    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PLEDGE_ANNOUNCE_SET, &sized("Siege at 8", 1)),
    );
    assert_eq!(
        world.clan_notices.get(&CLAN),
        Some(&(true, "Siege at 8".to_string()))
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(c,
        db::DbCommand::SaveClanNotice { clan_id: CLAN, enabled: true, notice } if notice == "Siege at 8")));
    let pkts = drain(&mut a);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_SHOW_INFO_UPDATE))
    );

    on_packet(&mut world, 2, ex_packet(exop::EX_PLEDGE_ANNOUNCE, &[]));
    let pkts = drain(&mut b);
    let pos = |op| pkts.iter().position(|p| is_ex(p, op)).unwrap();
    assert!(
        pos(server_packets::opcodes::EX_PLEDGE_SHOW_INFO_UPDATE)
            < pos(server_packets::opcodes::EX_PLEDGE_ANNOUNCE)
    );
    let ann = &pkts[pos(server_packets::opcodes::EX_PLEDGE_ANNOUNCE)];
    let mut r = commons::network::PacketReader::new(&ann[3..]);
    assert_eq!(r.read_sized_string().as_deref(), Some("Siege at 8"));
    assert_eq!(r.read_u8(), Some(1));
}

/// A notice past 8192 characters is cut to 8191 (`storeNotice`).
#[test]
fn announce_set_truncates_long_notices() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, CLAN, &[3001]);
    let long = "x".repeat(9000);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PLEDGE_ANNOUNCE_SET, &sized(&long, 0)),
    );
    let (enabled, notice) = world.clan_notices[&CLAN].clone();
    assert!(!enabled);
    assert_eq!(notice.len(), 8191);
}
