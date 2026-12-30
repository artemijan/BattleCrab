//! G31 slice 4: the login-ban relay (Java `setAccountAccesslevel` →
//! `ChangeAccessLevel`) and the editchar IP tools (`find_ip`/`find_dualbox`/
//! `tracert`).

use super::*;

use crate::game_loop::admin::moderation::dualbox_ips;
use network::loginlink::LoginLinkCommand;

/// `ChangeAccessLevel` to the login server, -1 or 0; the ban drops whoever is
/// online on the account.
#[test]
fn login_ban_and_unban_relay_the_access_level() {
    for (command, access, online) in [("login_ban", -1, false), ("login_unban", 0, true)] {
        let (mut world, _db_tx, _db_rx, mut link_rx) = admin_world();
        // The session accounts are all "bob" (the test session fixture).
        let _gm = ingame_player_access(&mut world, 1, 7401, 100);
        let _victim = ingame_player_access(&mut world, 2, 7402, 0);
        drain_rx(&mut link_rx);

        gm(&mut world, 1, &format!("{command} bob"));

        assert!(
            drain_rx(&mut link_rx).iter().any(|c| matches!(
                c,
                LoginLinkCommand::SetAccountAccessLevel { account, level }
                    if account == "bob" && *level == access
            )),
            "{command} relayed"
        );
        assert_eq!(world.clients.get(&2).is_some(), online, "{command}");
    }
}

#[test]
fn find_ip_lists_only_matching_players() {
    // The test session fixture connects everyone from 127.0.0.1.
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 3001, 100);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain(&mut gm_rx);

    gm(&mut world, 1, "find_ip 127.0.0.1");
    let html = served_html(&mut gm_rx).expect("ipfind.htm");
    assert!(html.contains("P3001") && html.contains("P3002"), "{html}");

    gm(&mut world, 1, "find_ip 10.0.0.9");
    let html = served_html(&mut gm_rx).expect("ipfind.htm");
    assert!(!html.contains("P3002"), "a different IP matches nobody");
}

#[test]
fn find_dualbox_reports_ips_at_or_above_the_threshold() {
    let (mut world, ..) = admin_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    // Two clients share 127.0.0.1 → a dualbox at threshold 2.
    assert_eq!(
        dualbox_ips(&world, 2, false),
        vec![("127.0.0.1".to_string(), 2)],
        "shared IP reported"
    );
    // Threshold 3 is above the pair → nothing.
    assert!(dualbox_ips(&world, 3, false).is_empty());
}

// --- AdminRepairChar (G33 tail) ---------------------------------------------

#[test]
fn repair_queues_a_db_command_only_for_an_offline_character() {
    use db::DbCommand;
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    let _gm = ingame_player_access(&mut world, 1, 7401, 100);
    drain_db(&mut db_rx);

    // Offline target → a RepairCharacter command is queued.
    gm(&mut world, 1, "repair Ghost");
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            DbCommand::RepairCharacter { char_name } if char_name == "Ghost"
        )),
        "offline repair queued"
    );

    // Online target → guarded, nothing queued (autosave would overwrite it).
    let _victim = ingame_player_access(&mut world, 2, 7402, 0); // name "P7402"
    drain_db(&mut db_rx);
    gm(&mut world, 1, "repair P7402");
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::RepairCharacter { .. })),
        "online character is not repaired"
    );
}
