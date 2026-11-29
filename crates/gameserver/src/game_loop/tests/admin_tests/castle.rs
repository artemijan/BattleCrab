//! `admin/castle.rs`, `admin/pledge.rs`, `admin/grand_boss.rs` — the
//! residence, clan and grand-boss management panels.

use super::*;

/// `//grandboss` opens the boss menu; `//grandboss <id>` shows one boss's live
/// status/respawn from `world.grand_bosses`; the per-boss action buttons hit the
/// unported boss AI (Java NPEs on the null AI, reproduced here). Port of
/// `AdminGrandBoss`.
#[test]
fn admin_grandboss_status_panel_and_actions() {
    use model::grand_boss::GrandBoss;
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    // Queen Ant alive (status 0); Antharas dead (status 3) with a known respawn.
    world.grand_bosses.insert(
        29001,
        GrandBoss {
            boss_id: 29001,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 1.0,
            current_mp: 1.0,
            status: 0,
        },
    );
    world.grand_bosses.insert(
        29068,
        GrandBoss {
            boss_id: 29068,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 1_700_000_000_000,
            current_hp: 1.0,
            current_mp: 1.0,
            status: 3,
        },
    );
    let mut rx = ingame_player_access(&mut world, 1, 6440, 100);
    drain(&mut rx);

    // Menu: the six-boss list.
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss"),
        ]
        .concat(),
    );
    let menu = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("grandboss menu html");
    assert!(!menu.contains("My text is missing"), "grandboss.htm found");
    assert!(
        menu.contains("admin_grandboss 29001"),
        "menu links to each boss"
    );

    // Queen Ant: alive → green, not-yet-respawned label.
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss 29001"),
        ]
        .concat(),
    );
    let qa = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("queenant html");
    assert!(
        qa.contains("Alive") && qa.contains("00FF00"),
        "alive status + green color"
    );
    assert!(
        qa.contains("Already respawned!"),
        "alive boss is not awaiting respawn"
    );

    // Antharas: dead → red, formatted respawn date (UTC). With no
    // `NoRestartZone` 70050 loaded, `getZoneById` is null → "Zone not found!".
    let antharas = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        on_packet(
            world,
            1,
            [
                vec![cop::SEND_BYPASS_BUILD_CMD],
                build_cmd_body("grandboss 29068"),
            ]
            .concat(),
        );
        drain(rx)
            .iter()
            .find_map(|p| decode_npc_html(p))
            .expect("antharas html")
    };
    let an = antharas(&mut world, &mut rx);
    assert!(
        an.contains("Dead") && an.contains("FF0000"),
        "dead status + red color"
    );
    assert!(an.contains("2023-11-14 22:13:20"), "formatted respawn time");
    assert!(an.contains("Zone not found!"));

    // The nest loaded (with the GM standing in it): a count. A zone of the
    // same id but another type is still "not found" — the lookup is by class.
    let mut nest = super::super::zone_kinds_tests::zone_at_origin(
        crate::data::zone_data::ZoneKind::Peace,
        None,
    );
    nest.id = 70050;
    world.data.zone_data.zones.push(nest.clone());
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&6440)
    {
        (p.x, p.y, p.z) = (0, 0, 0);
    }
    assert!(antharas(&mut world, &mut rx).contains("Zone not found!"));
    nest.kind = crate::data::zone_data::ZoneKind::NoRestart;
    world.data.zone_data.zones.push(nest);
    let an = antharas(&mut world, &mut rx);
    assert!(!an.contains("Zone not found!"), "{an}");
    assert!(an.contains(">1<"), "the GM is counted: {an}");

    // A boss with no `grandboss_data` row: `getStatSet(id)` is null and
    // `getLong` NPEs before the page is built.
    world.grand_bosses.remove(&29068);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss 29068"),
        ]
        .concat(),
    );
    let m = drain(&mut rx);
    assert!(!has_opcode(&m, server_packets::opcodes::NPC_HTML_MESSAGE));
    assert!(m.iter().filter_map(|p| sysmsg_text(p)).any(|t| t
        == "Exception during execution of  'admin_grandboss 29068': java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.util.StatSet.getLong(String)\" because \"info\" is null"));

    // Action buttons: no arg → Usage; unsupported id → Wrong ID; supported id →
    // the dist's null-AI NPE, with no status page.
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss_skip"),
        ]
        .concat(),
    );
    let m = drain(&mut rx);
    assert!(
        m.iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t == "Usage: //grandboss_skip Id")
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss_skip 29014"),
        ]
        .concat(),
    );
    let m = drain(&mut rx);
    assert!(
        m.iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t == "Wrong ID!"),
        "skip is Antharas-only"
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("grandboss_skip 29068"),
        ]
        .concat(),
    );
    let m = drain(&mut rx);
    assert!(
        m.iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t == "Exception during execution of  'admin_grandboss_skip 29068': java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.mechanics.script.Quest.notifyEvent(String, org.l2jmobius.gameserver.entity.actor.Npc, org.l2jmobius.gameserver.entity.actor.Player)\" because the return value of \"handlers.chat.commands.admin.AdminGrandBoss.antharasAi()\" is null"),
        "the dist's null AI NPEs"
    );
    assert!(
        !has_opcode(&m, server_packets::opcodes::NPC_HTML_MESSAGE),
        "NPE path shows no status page"
    );
}

/// `//castlemanage` shows a castle's page; `setOwner` assigns the targeted
/// clanned player's clan + side, `switchSide` flips it, `takeCastle` strips it;
/// siege actions report unavailable. Port of AdminCastle.
#[test]
fn admin_castlemanage_ownership_and_side() {
    use model::castle::CastleSide;
    use model::clan::{Clan, ClanMember};
    const ROOT: &str = crate::data::DIST_GAME;
    let (mut world, _db_tx, mut db_rx, _link) = admin_world();
    world.data.root = ROOT.to_string();
    world.castles = vec![castle_row(3, "Giran")];
    world.clans.insert(
        500,
        Clan {
            sub_pledge_skills: Default::default(),
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: 500,
            name: "Owners".into(),
            leader_id: 8002,
            level: 5,
            reputation_score: 0,
            castle_id: 0,
            members: vec![ClanMember {
                level: 40,
                ..clan_member_p(8002)
            }],
            skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    let mut rx = ingame_player_access(&mut world, 1, 8001, 100);
    let _t = ingame_player_access(&mut world, 2, 8002, 0);
    world
        .objects
        .get_component_mut::<Player>(&8002)
        .unwrap()
        .clan_id = 500;
    world.objects.add_components(&8001, TargetRef(Some(8002)));
    drain(&mut rx);

    // //castlemanage 3 → the page, unowned + neutral.
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3"),
        ]
        .concat(),
    );
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("castle page");
    assert!(
        page.contains("Giran") && page.contains("NPC"),
        "unowned castle shows NPC"
    );

    // //castlemanage 3 setOwner LIGHT → clan 500 owns Giran on the light side.
    drain_db(&mut db_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 setOwner LIGHT"),
        ]
        .concat(),
    );
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("castle page");
    assert_eq!(world.castles[0].side, CastleSide::Light, "side set");
    assert_eq!(world.clans[&500].castle_id, 3, "clan owns the castle");
    assert!(
        page.contains("Owners") && page.contains("Light"),
        "owner + side displayed"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::UpdateClanCastle {
                clan_id: 500,
                castle_id: 3
            }
        )),
        "persisted"
    );

    // //castlemanage 3 switchSide → Dark.
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 switchSide"),
        ]
        .concat(),
    );
    drain(&mut rx);
    assert_eq!(world.castles[0].side, CastleSide::Dark, "side switched");

    // //castlemanage 3 takeCastle → unowned + reverted to NEUTRAL (Java removeOwner).
    drain_db(&mut db_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 takeCastle"),
        ]
        .concat(),
    );
    drain(&mut rx);
    assert_eq!(world.clans[&500].castle_id, 0, "ownership removed");
    assert_eq!(
        world.castles[0].side,
        CastleSide::Neutral,
        "side reverts to neutral on take"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c, db::DbCommand::UpdateCastleSide { castle_id: 3, side } if side == "NEUTRAL")), "neutral side persisted");

    // //castlemanage 3 startSiege → no attackers registered.
    world.sieges.insert(3, model::siege::Siege::new(3));
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 startSiege"),
        ]
        .concat(),
    );
    let msgs: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| sysmsg_text(p))
        .collect();
    assert!(
        msgs.iter().any(|t| t.contains("not registered any clan")),
        "siege needs an attacker"
    );
}

/// The `//castlemanage <id>` siege actions: register/remove attackers &
/// defenders (`siege_clans`), and the start/stop state transition. Port of
/// AdminCastle's siege branch over the model/siege slice.
#[test]
fn admin_castlemanage_siege_registration_and_state() {
    use model::clan::{Clan, ClanMember};
    use model::siege::Siege;
    const ROOT: &str = crate::data::DIST_GAME;
    let (mut world, _db_tx, mut db_rx, _link) = admin_world();
    world.data.root = ROOT.to_string();
    world.castles = vec![castle_row(3, "Giran")];
    world.sieges.insert(3, Siege::new(3));
    world.clans.insert(
        700,
        Clan {
            sub_pledge_skills: Default::default(),
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: 700,
            name: "Besiegers".into(),
            leader_id: 8102,
            level: 5,
            reputation_score: 0,
            castle_id: 0,
            members: vec![ClanMember {
                level: 40,
                ..clan_member_p(8102)
            }],
            skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    let mut rx = ingame_player_access(&mut world, 1, 8101, 100);
    let mut target_rx = ingame_player_access(&mut world, 2, 8102, 0);
    world
        .objects
        .get_component_mut::<Player>(&8102)
        .unwrap()
        .clan_id = 700;
    world.objects.add_components(&8101, TargetRef(Some(8102)));
    drain(&mut rx);

    // addAttacker → clan 700 registered + persisted.
    drain_db(&mut db_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 addAttacker"),
        ]
        .concat(),
    );
    assert!(
        world.sieges[&3].has_attackers() && world.sieges[&3].is_registered(700),
        "attacker registered"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::SaveSiegeClan {
                castle_id: 3,
                clan_id: 700,
                kind: 1
            }
        )),
        "persisted attacker"
    );

    // addAttacker again → already requested, told to the target (Java's
    // `registerAttacker(target, true)` answers its player).
    drain(&mut target_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 addAttacker"),
        ]
        .concat(),
    );
    assert!(
        ids_after_opcode(
            &drain(&mut target_rx),
            server_packets::opcodes::SYSTEM_MESSAGE
        )
        .contains(&server_packets::sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE),
        "duplicate registration refused"
    );
    assert!(
        !ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE),
        "not to the GM"
    );

    // startSiege → in progress + "siege has started" announced to everyone.
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 startSiege"),
        ]
        .concat(),
    );
    assert!(world.sieges[&3].in_progress, "siege started");
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_S1_SIEGE_HAS_STARTED),
        "start announced"
    );
    // stopSiege → ended + "siege has finished".
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 stopSiege"),
        ]
        .concat(),
    );
    assert!(!world.sieges[&3].in_progress, "siege stopped");
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_S1_SIEGE_HAS_FINISHED),
        "end announced"
    );

    // Re-start, then let the scheduled auto-end fire (Siege.ScheduleEndSiegeTask).
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 startSiege"),
        ]
        .concat(),
    );
    assert!(world.sieges[&3].in_progress);
    drain(&mut rx);
    world.tick += 120 * 60 * 10 + 1; // past the 120-minute window (100 ms ticks)
    apply_due_tasks(&mut world);
    assert!(
        !world.sieges[&3].in_progress,
        "auto-ended after the siege window"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_S1_SIEGE_HAS_FINISHED),
        "auto-end announced"
    );

    // removeDeffender strips the target's clan (Java quirk) + persists.
    drain(&mut rx);
    drain_db(&mut db_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 3 removeDeffender"),
        ]
        .concat(),
    );
    assert!(
        !world.sieges[&3].is_registered(700),
        "clan removed from the siege"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::RemoveSiegeClan {
                castle_id: 3,
                clan_id: 700
            }
        )),
        "persisted removal"
    );
}

/// **`//clan_changeleader` swaps the leader immediately** — clan record,
/// both players' leader flags/privileges, and the clan-wide SM.
#[test]
fn clan_changeleader_swaps_leader() {
    use model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    let mut old_rx = ingame_player_access(&mut world, 2, 7602, 0);
    let mut new_rx = ingame_player_access(&mut world, 3, 7603, 0);
    // Clan 600: 7602 leads, 7603 is a member.
    world.clans.insert(
        600,
        Clan {
            sub_pledge_skills: Default::default(),
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: 600,
            name: "Swap".into(),
            leader_id: 7602,
            level: 3,
            reputation_score: 0,
            castle_id: 0,
            members: vec![clan_member(7602, "Old"), clan_member(7603, "New")],
            skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    for oid in [7602, 7603] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = 600;
    }
    world
        .objects
        .get_component_mut::<Player>(&7602)
        .unwrap()
        .clan_leader = true;
    world.objects.add_components(&7601, TargetRef(Some(7603)));
    drain(&mut gm_rx);
    drain(&mut old_rx);
    drain(&mut new_rx);

    // `admin_clan_changeleader` is confirmDlg-gated — answer "yes".
    on_packet(&mut world, 1, build_admin("clan_changeleader"));
    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
    assert_eq!(
        world.clans.get(&600).unwrap().leader_id,
        7603,
        "clan record"
    );
    assert!(
        world
            .objects
            .get_component::<Player>(&7603)
            .unwrap()
            .clan_leader,
        "new leader flagged"
    );
    assert!(
        !world
            .objects
            .get_component::<Player>(&7602)
            .unwrap()
            .clan_leader,
        "old leader unflagged"
    );
    assert!(
        has_system_message(
            &drain(&mut new_rx),
            server_packets::sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1
        ),
        "the clan is told"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .all(|p| system_message_text(p).is_none()),
        "Java says nothing to the GM"
    );

    // `//clan_info` by name, and Java's lookup failures.
    on_packet(&mut world, 1, build_admin("clan_info Nobody"));
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::INCORRECT_NAME_PLEASE_TRY_AGAIN
    ));
    on_packet(&mut world, 1, build_admin("clan_info 999999"));
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::THAT_PLAYER_IS_NOT_ONLINE
    ));
    on_packet(&mut world, 1, build_admin("clan_info 7601"));
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER
    ));
    drop((old_rx, new_rx));
}

/// Insert a minimal clan led by `leader_id` and enrol every `members` player.
fn seed_clan(world: &mut World, clan_id: i32, leader_id: i32, members: &[i32]) {
    world.clans.insert(
        clan_id,
        Clan {
            sub_pledge_skills: Default::default(),
            mercenaries: Default::default(),
            exp: 0,
            rank: 0,
            vars: Default::default(),
            id: clan_id,
            name: "Tail".into(),
            leader_id,
            level: 3,
            reputation_score: 0,
            castle_id: 0,
            members: Vec::new(),
            skills: Default::default(),
            warehouse: Default::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: Default::default(),
            new_leader_id: 0,
            sub_pledges: Default::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            blood_alliance_count: 0,
        },
    );
    for oid in members {
        world
            .objects
            .get_component_mut::<Player>(oid)
            .unwrap()
            .clan_id = clan_id;
    }
}

/// `AdminPledge` (Essence): a bad or out-of-range level is "Level
/// incorrect." with the usage line and the panel; a set level leaves the
/// panel closed. Anyone but a clan leader is "S1 is not a clan leader.", and
/// `arena` falls through into "Clan command not allowed." and the panel.
#[test]
fn pledge_follows_java() {
    use model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7801, 100);
    let _member_rx = ingame_player_access(&mut world, 2, 7802, 0);
    let _plain_rx = ingame_player_access(&mut world, 3, 7803, 0);
    seed_clan(&mut world, 700, 7802, &[7802]);
    let texts = |pkts: &[Vec<u8>]| -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    };

    // Not a leader (the target has no clan at all).
    world.objects.add_components(&7801, TargetRef(Some(7803)));
    drain(&mut gm_rx);
    on_packet(&mut world, 1, build_admin("pledge setlevel 5"));
    let pkts = drain(&mut gm_rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::sm_ids::S1_IS_NOT_A_CLAN_LEADER)
    );
    assert!(has_admin_html(&pkts));

    world.objects.add_components(&7801, TargetRef(Some(7802)));
    for bad in ["abc", "99"] {
        on_packet(
            &mut world,
            1,
            build_admin(&format!("pledge setlevel {bad}")),
        );
        let pkts = drain(&mut gm_rx);
        assert_eq!(
            texts(&pkts),
            [
                "Level incorrect.",
                "Usage: //pledge <setlevel|rep> <number>"
            ]
        );
        assert!(has_admin_html(&pkts));
    }
    assert_eq!(world.clans.get(&700).unwrap().level, 3);

    // In range: the level, and the clan exp set to the level's, credited to
    // the GM; the panel stays closed.
    on_packet(&mut world, 1, build_admin("pledge setlevel 5"));
    let pkts = drain(&mut gm_rx);
    assert!(!has_admin_html(&pkts));
    let clan = world.clans.get(&700).unwrap();
    assert_eq!((clan.level, clan.exp), (5, 500_000));
    assert_eq!(clan.vars.get_int("CONTRIBUTION_7801"), 500_000);

    on_packet(&mut world, 1, build_admin("pledge arena 3"));
    let pkts = drain(&mut gm_rx);
    assert_eq!(
        texts(&pkts),
        [
            "You set 3 Monster Arena stage for clan Tail",
            "Clan command not allowed."
        ]
    );
    assert!(has_admin_html(&pkts));
    assert_eq!(
        crate::game_loop::upkeep::global_vars::get_i64(&world, "MA_C700", 0),
        3
    );

    on_packet(&mut world, 1, build_admin("pledge"));
    assert_eq!(texts(&drain(&mut gm_rx)), ["Not allowed Action on Clan"]);
    on_packet(&mut world, 1, build_admin("pledge info Nobody"));
    assert!(
        drain(&mut gm_rx).is_empty(),
        "no clan by that name: nothing"
    );
}

/// Java `AdminClanHall`: `id=` opens the hall's page, every action lands back
/// on it, `give` to a clanless target refuses and frees the hall anyway, an
/// unknown hall says so twice before the list, and `cancelFunc` without a
/// value is the handler's `NumberFormatException` line.
#[test]
fn clanhall_follows_java() {
    use crate::model::clan_hall::{ClanHall, ClanHallGrade, ClanHallType};
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7701, 100);
    let _user = ingame_player_access(&mut world, 2, 7702, 0);
    world.clan_halls.insert(
        21,
        ClanHall {
            id: 21,
            name: "Hall".into(),
            grade: ClanHallGrade::B,
            hall_type: ClanHallType::Auctionable,
            min_bid: 0,
            lease: 0,
            deposit: 0,
            npcs: Vec::new(),
            doors: Vec::new(),
            owner_restart: (0, 0, 0),
            banish: (0, 0, 0),
            owner_id: 900,
            paid_until: 0,
        },
    );
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("clanhall id=21"));
    let html = last_admin_html(&drain(&mut gm_rx)).expect("detail page");
    assert!(
        html.contains("B Grade") && html.contains("30 square feet"),
        "{html}"
    );
    assert!(html.contains("This Clan Hall doesn't have any Function yet."));

    world
        .objects
        .add_components(&7701, model::components::combat::TargetRef(Some(7702)));
    on_packet(&mut world, 1, build_admin("clanhall id=21 action=give"));
    let pkts = drain(&mut gm_rx);
    assert!(has_system_message(
        &pkts,
        server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET
    ));
    assert_eq!(world.clan_halls[&21].owner_id, 0, "freed all the same");
    assert!(last_admin_html(&pkts).is_some(), "back on the page");

    on_packet(&mut world, 1, build_admin("clanhall id=99 action=take"));
    let pkts = drain(&mut gm_rx);
    assert_eq!(
        pkts.iter()
            .filter_map(|p| system_message_text(p))
            .filter(|t| t == "Clan Hall with id 99 does not exist!")
            .count(),
        2
    );
    assert!(last_admin_html(&pkts).is_some_and(|h| h.contains("Clan Hall List")));

    on_packet(
        &mut world,
        1,
        build_admin("clanhall id=21 action=cancelFunc"),
    );
    assert_eq!(
        drain(&mut gm_rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["Exception during execution of  'admin_clanhall id=21 action=cancelFunc': java.lang.NumberFormatException: Cannot parse null string: null".to_string()]
    );
}

/// `AdminCastle`'s two throws: digits past `int` are `parseInt`'s
/// `NumberFormatException`, and a side word `CastleSide` lacks is
/// `Enum.valueOf`'s `IllegalArgumentException`, which skips the castle page.
#[test]
fn castlemanage_throws_as_java_does() {
    use model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    world.castles = vec![castle_row(3, "Giran")];
    let mut gm_rx = ingame_player_access(&mut world, 1, 8201, 100);
    let _t = ingame_player_access(&mut world, 2, 8202, 0);
    seed_clan(&mut world, 710, 8202, &[8202]);
    world.objects.add_components(&8201, TargetRef(Some(8202)));
    drain(&mut gm_rx);
    let texts = |pkts: &[Vec<u8>]| -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    };

    on_packet(&mut world, 1, build_admin("castlemanage 99999999999"));
    let t = texts(&drain(&mut gm_rx));
    assert!(
        t.len() == 1 && t[0].contains("NumberFormatException: For input string: \"99999999999\""),
        "{t:?}"
    );

    on_packet(&mut world, 1, build_admin("castlemanage 3 setOwner purple"));
    let pkts = drain(&mut gm_rx);
    let t = texts(&pkts);
    assert!(
        t.len() == 1
            && t[0].contains(
                "No enum constant org.l2jmobius.gameserver.mechanics.siege.CastleSide.PURPLE"
            ),
        "{t:?}"
    );
    assert!(!has_admin_html(&pkts));
    assert_eq!(world.clans.get(&710).unwrap().castle_id, 0);
}
