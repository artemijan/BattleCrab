//! `admin/castle.rs`, `admin/pledge.rs`, `admin/grand_boss.rs` — the
//! residence, clan and grand-boss management panels.

use super::*;

/// `//grandboss` opens the boss menu; `//grandboss <id>` shows one boss's live
/// status/respawn from `world.grand_bosses`. Port of `AdminGrandBoss`.
#[test]
fn admin_grandboss_shows_the_menu_and_each_bosss_state() {
    use model::grand_boss::GrandBoss;
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    // Queen Ant alive (status 0); Antharas dead (status 3) with a known respawn.
    world.grand_bosses.insert(29001, test_grand_boss(29001));
    let antharas = GrandBoss {
        respawn_time: 1_700_000_000_000,
        status: 3,
        ..test_grand_boss(29068)
    };
    world.grand_bosses.insert(29068, antharas);
    let mut rx = ingame_player_access(&mut world, 1, 6440, 100);
    let mut page = |command: &str| {
        drain(&mut rx);
        gm(&mut world, 1, command);
        served_html(&mut rx).expect("an html page")
    };

    let menu = page("grandboss");
    assert!(!menu.contains("My text is missing"), "grandboss.htm found");
    assert!(
        menu.contains("admin_grandboss 29001"),
        "menu links to each boss"
    );

    // Queen Ant: alive → green, not-yet-respawned label.
    let qa = page("grandboss 29001");
    assert!(
        qa.contains("Alive") && qa.contains("00FF00"),
        "alive status + green color"
    );
    assert!(
        qa.contains("Already respawned!"),
        "alive boss is not awaiting respawn"
    );

    // Antharas: dead → red, formatted respawn date (UTC).
    let an = page("grandboss 29068");
    assert!(
        an.contains("Dead") && an.contains("FF0000"),
        "dead status + red color"
    );
    assert!(an.contains("2023-11-14 22:13:20"), "formatted respawn time");
    // Antharas has a nest zone (`NoRestartZone` 70050), so the panel shows a
    // **count** — 0 here, with nobody in the lair.
    assert!(
        an.contains("<font color=FF9900>0</font>") || an.contains(">0<"),
        "the nest's occupancy is counted, not stubbed"
    );
    assert!(
        !an.contains("Zone not found!"),
        "…and the not-found fallback is gone for a boss that has a zone"
    );
}

/// The per-boss action buttons go to the boss scripts, which answer the GM,
/// and redraw the page; no id is the usage line, a boss without the action is
/// "Wrong ID!".
#[test]
fn admin_grandboss_skip_is_answered_by_the_boss_script() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let antharas = model::grand_boss::GrandBoss {
        status: 3,
        ..test_grand_boss(29068)
    };
    world.grand_bosses.insert(29068, antharas);
    let mut rx = ingame_player_access(&mut world, 1, 6440, 100);

    for (command, answer) in [
        ("grandboss_skip", "Usage: //grandboss_skip Id"),
        ("grandboss_skip 29014", "Wrong ID!"),
        // A dead Antharas has no waiting time to skip.
        (
            "grandboss_skip 29068",
            "Antharas: You can't skip waiting time right now!",
        ),
    ] {
        drain(&mut rx);
        gm(&mut world, 1, command);
        let pkts = drain(&mut rx);
        let answers: Vec<String> = pkts.iter().filter_map(|p| sysmsg_text(p)).collect();
        assert!(
            answers.iter().any(|t| t == answer),
            "{command}: {answers:?}"
        );
        if command.ends_with("29068") {
            assert!(has_admin_html(&pkts), "the status page is redrawn");
        }
    }
}

/// Giran, a GM on client 1 who has the leader of clan 500 targeted, and what
/// each of the two is sent.
fn castlemanage_world() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.castles = vec![castle_row(3, "Giran")];
    world.sieges.insert(3, model::siege::Siege::new(3));
    let mut clan = test_clan(500, 8002);
    clan.members = vec![clan_leader(8002)];
    world.clans.insert(500, clan);
    let gm_rx = ingame_player_access(&mut world, 1, 8001, 100);
    let leader_rx = ingame_player_access(&mut world, 2, 8002, 0);
    world.player_mut(8002).clan_id = 500;
    world.objects.add_components(&8001, TargetRef(Some(8002)));
    (world, db_rx, gm_rx, leader_rx)
}

/// `//castlemanage` shows a castle's page; `setOwner` assigns the targeted
/// clanned player's clan + side, `switchSide` flips it, `takeCastle` strips it.
/// Port of AdminCastle.
#[test]
fn admin_castlemanage_ownership_and_side() {
    use model::castle::CastleSide;
    let (mut world, mut db_rx, mut rx, _leader_rx) = castlemanage_world();
    let page = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, action: &str| {
        drain(rx);
        gm(world, 1, &format!("castlemanage 3{action}"));
        served_html(rx).expect("castle page")
    };

    let html = page(&mut world, &mut rx, "");
    assert!(
        html.contains("Giran") && html.contains("NPC"),
        "unowned castle shows NPC"
    );

    drain_db(&mut db_rx);
    let html = page(&mut world, &mut rx, " setOwner LIGHT");
    assert_eq!(world.castles[0].side, CastleSide::Light, "side set");
    assert_eq!(world.clans[&500].castle_id, 3, "clan owns the castle");
    assert!(
        html.contains("Clan500") && html.contains("Light"),
        "owner + side displayed"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::UpdateClanCastle {
                clan_id: 500,
                castle_id: 3
            }
        )),
        "persisted"
    );

    gm(&mut world, 1, "castlemanage 3 switchSide");
    assert_eq!(world.castles[0].side, CastleSide::Dark, "side switched");

    // takeCastle → unowned + reverted to NEUTRAL (Java removeOwner).
    drain_db(&mut db_rx);
    gm(&mut world, 1, "castlemanage 3 takeCastle");
    assert_eq!(world.clans[&500].castle_id, 0, "ownership removed");
    assert_eq!(
        world.castles[0].side,
        CastleSide::Neutral,
        "side reverts to neutral on take"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c, db::DbCommand::UpdateCastleSide { castle_id: 3, side } if side == "NEUTRAL")), "neutral side persisted");
}

/// The `//castlemanage <id>` siege actions: attackers go in and out of
/// `siege_clans`, and a siege needs one to start. Port of AdminCastle's siege
/// branch over the model/siege slice.
#[test]
fn admin_castlemanage_registers_and_removes_attackers() {
    let (mut world, mut db_rx, mut rx, mut leader_rx) = castlemanage_world();
    drain(&mut rx);
    gm(&mut world, 1, "castlemanage 3 startSiege");
    let msgs: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| sysmsg_text(p))
        .collect();
    assert!(
        msgs.iter().any(|t| t.contains("not registered any clan")),
        "siege needs an attacker"
    );
    assert!(!world.sieges[&3].in_progress);

    drain_db(&mut db_rx);
    gm(&mut world, 1, "castlemanage 3 addAttacker");
    assert!(
        world.sieges[&3].has_attackers() && world.sieges[&3].is_registered(500),
        "attacker registered"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::SaveSiegeClan {
                castle_id: 3,
                clan_id: 500,
                kind: 1
            }
        )),
        "persisted attacker"
    );

    // addAttacker again → already requested, told to the target (Java
    // `registerAttacker` messages the player it registers).
    drain(&mut leader_rx);
    gm(&mut world, 1, "castlemanage 3 addAttacker");
    assert!(
        has_sm(
            &drain(&mut leader_rx),
            server_packets::sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE
        ),
        "duplicate registration refused"
    );

    // removeDeffender strips the target's clan (Java quirk) + persists.
    drain_db(&mut db_rx);
    gm(&mut world, 1, "castlemanage 3 removeDeffender");
    assert!(
        !world.sieges[&3].is_registered(500),
        "clan removed from the siege"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::RemoveSiegeClan {
                castle_id: 3,
                clan_id: 500
            }
        )),
        "persisted removal"
    );
}

/// A GM's siege ends on `stopSiege` or when `Siege.ScheduleEndSiegeTask` runs
/// out. Start and end are announced, and `endSiege` clears the roster
/// (`clearSiegeClan`), so the attacker has to sign up again.
#[test]
fn admin_started_siege_ends_by_command_or_by_the_clock() {
    use server_packets::sm_ids::{THE_S1_SIEGE_HAS_FINISHED, THE_S1_SIEGE_HAS_STARTED};
    let (mut world, _db_rx, mut rx, _leader_rx) = castlemanage_world();
    for by_command in [true, false] {
        gm(&mut world, 1, "castlemanage 3 addAttacker");
        drain(&mut rx);
        gm(&mut world, 1, "castlemanage 3 startSiege");
        assert!(world.sieges[&3].in_progress, "siege started");
        assert!(
            has_sm(&drain(&mut rx), THE_S1_SIEGE_HAS_STARTED),
            "start announced"
        );
        if by_command {
            gm(&mut world, 1, "castlemanage 3 stopSiege");
        } else {
            world.tick = world.sieges[&3].siege_end_tick - 1;
            advance_ticks(&mut world, 1);
        }
        assert!(
            !world.sieges[&3].in_progress,
            "ended, by command: {by_command}"
        );
        assert!(
            has_sm(&drain(&mut rx), THE_S1_SIEGE_HAS_FINISHED),
            "end announced, by command: {by_command}"
        );
        assert!(!world.sieges[&3].has_attackers(), "the roster was cleared");
    }
}

/// **`//clan_changeleader` swaps the leader immediately** — clan record,
/// both players' leader flags/privileges, and the clan-wide SM.
#[test]
fn clan_changeleader_swaps_leader() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    let mut old_rx = ingame_player_access(&mut world, 2, 7602, 0);
    let mut new_rx = ingame_player_access(&mut world, 3, 7603, 0);
    // Clan 600: 7602 leads, 7603 is a member.
    let mut clan = test_clan(600, 7602);
    // `getClanMember(objectId)`: the new leader must be on the roster.
    clan.members = vec![clan_member_p(7602), clan_member_p(7603)];
    world.clans.insert(600, clan);
    for oid in [7602, 7603] {
        world.player_mut(oid).clan_id = 600;
    }
    let old_leader = world.player_mut(7602);
    old_leader.clan_leader = true;
    old_leader.clan_privs = model::clan::ALL_CLAN_PRIVILEGES;
    world.objects.add_components(&7601, TargetRef(Some(7603)));
    drain(&mut gm_rx);
    drain(&mut old_rx);
    drain(&mut new_rx);

    // `admin_clan_changeleader` is confirmDlg-gated — answer "yes".
    gm_cmd_confirmed(&mut world, "clan_changeleader");
    assert_eq!(
        world.clans.get(&600).unwrap().leader_id,
        7603,
        "clan record"
    );
    assert!(world.player(7603).clan_leader, "new leader flagged");
    assert!(!world.player(7602).clan_leader, "old leader unflagged");
    let privs = |oid: i32| world.player(oid).clan_privs;
    assert_eq!(
        privs(7603),
        model::clan::ALL_CLAN_PRIVILEGES,
        "every privilege goes to the new leader"
    );
    assert_eq!(privs(7602), 0, "and leaves the old one");
    for (rx, told) in [
        (&mut old_rx, true),
        (&mut new_rx, true),
        (&mut gm_rx, false),
    ] {
        assert_eq!(
            has_sm(
                &drain(rx),
                server_packets::sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1
            ),
            told,
            "the clan is told, the GM outside it is not"
        );
    }
}

/// Salvation's `AdminPledge` catches a bad `setlevel` number itself: "Level
/// incorrect.", the usage line and the Game panel, the same as an
/// out-of-range level.
#[test]
fn pledge_setlevel_refusals_reopen_the_panel() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7801, 100);
    let _member_rx = ingame_player_access(&mut world, 2, 7802, 0);
    world.clans.insert(700, test_clan(700, 7802));
    world.player_mut(7802).clan_id = 700;
    world.objects.add_components(&7801, TargetRef(Some(7802)));
    drain(&mut gm_rx);

    for cmd in ["pledge setlevel abc", "pledge setlevel 99"] {
        gm(&mut world, 1, cmd);
        let pkts = drain(&mut gm_rx);
        let texts: Vec<String> = pkts.iter().filter_map(|p| sysmsg_text(p)).collect();
        assert_eq!(
            texts,
            vec![
                "Level incorrect.".to_string(),
                "Usage: //pledge <setlevel|rep> <number>".to_string()
            ],
            "{cmd}"
        );
        assert!(has_admin_html(&pkts), "{cmd}: the Game panel comes back");
    }
    assert_eq!(
        world.clans.get(&700).unwrap().level,
        5,
        "neither refusal changed the clan"
    );
}
