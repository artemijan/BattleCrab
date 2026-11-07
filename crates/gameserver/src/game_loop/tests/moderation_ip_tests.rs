//! The account ban's login-server relay (`PunishmentManager.startPunishment`
//! → `ChangeAccessLevel`), `AdminRepairChar`, and the editchar IP tools
//! (`find_ip`/`find_dualbox`/`tracert`).

use super::*;

use crate::game_loop::admin::moderation::{characters_from_ip, dualbox_ips};
use crate::loginlink::LoginLinkCommand;

/// Drain the pending game→login commands.
fn drain_link(rx: &mut UnboundedReceiver<LoginLinkCommand>) -> Vec<LoginLinkCommand> {
    let mut out = Vec::new();
    while let Ok(c) = rx.try_recv() {
        out.push(c);
    }
    out
}

/// A GM command and its confirmation.
fn confirmed(world: &mut World, client_id: u32, cmd: &str) {
    on_packet(world, client_id, build_admin(cmd));
    on_packet(
        world,
        client_id,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

/// `//ban_acc`: the account's access level goes to the login server as `-1`
/// and its players are disconnected; `//unban_acc` sends `0`.
#[test]
fn an_account_ban_relays_the_access_level_and_kicks_the_account() {
    let (mut world, _db_tx, _db_rx, mut link_rx) = admin_world();
    // The session accounts are all "bob" (the test session fixture).
    let _gm = ingame_player_access(&mut world, 1, 7401, 100);
    let _victim = ingame_player_access(&mut world, 2, 7402, 0);
    drain_link(&mut link_rx);

    confirmed(&mut world, 1, "ban_acc bob");
    assert!(
        drain_link(&mut link_rx).iter().any(|c| matches!(
            c,
            LoginLinkCommand::SetAccountAccessLevel { account, level }
                if account == "bob" && *level == -1
        )),
        "the ban is relayed"
    );
    assert!(
        world.clients.get(&2).is_none(),
        "a player on the banned account is disconnected"
    );

    let _gm2 = ingame_player_access(&mut world, 3, 7403, 100);
    confirmed(&mut world, 3, "unban_acc bob");
    assert!(drain_link(&mut link_rx).iter().any(|c| matches!(
        c,
        LoginLinkCommand::SetAccountAccessLevel { account, level }
            if account == "bob" && *level == 0
    )));
}

#[test]
fn find_ip_lists_only_matching_players() {
    // The test session fixture connects everyone from 127.0.0.1.
    let (mut world, ..) = admin_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    let mut hits = characters_from_ip(&world, "127.0.0.1");
    hits.sort_unstable();
    assert_eq!(hits, vec![3001, 3002], "both share the fixture IP");
    assert!(
        characters_from_ip(&world, "10.0.0.9").is_empty(),
        "a different IP matches nobody"
    );
}

#[test]
fn find_dualbox_reports_ips_at_or_above_the_threshold() {
    let (mut world, ..) = admin_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    // Two clients share 127.0.0.1 → a dualbox at threshold 2.
    assert_eq!(
        dualbox_ips(&world, 2),
        vec![("127.0.0.1".to_string(), 2)],
        "shared IP reported"
    );
    // Threshold 3 is above the pair → nothing.
    assert!(dualbox_ips(&world, 3).is_empty());
}

// --- AdminRepairChar (G33 tail) ---------------------------------------------

/// `//repair <name>` queues the database repair for any character, online or
/// not, and says nothing; a missing or extra name does nothing.
#[test]
fn repair_queues_the_db_command_by_name() {
    use crate::db::DbCommand;
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    let mut gm = ingame_player_access(&mut world, 1, 7401, 100);
    let _victim = ingame_player_access(&mut world, 2, 7402, 0); // name "P7402"
    drain_db(&mut db_rx);
    drain(&mut gm);

    for name in ["Ghost", "P7402"] {
        on_packet(&mut world, 1, build_admin(&format!("repair {name}")));
        assert!(
            drain_db(&mut db_rx).iter().any(|c| matches!(
                c,
                DbCommand::RepairCharacter { char_name } if char_name == name
            )),
            "{name} repaired"
        );
    }
    assert_eq!(count_system_messages(&drain(&mut gm)), 0);

    on_packet(&mut world, 1, build_admin("repair Ghost extra"));
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::RepairCharacter { .. }))
    );
}
