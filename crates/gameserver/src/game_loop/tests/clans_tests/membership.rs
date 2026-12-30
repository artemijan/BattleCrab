//! Joining and leaving a clan: creating one, the clan master dialog, the
//! roster and its chat, invite/withdraw/oust, dissolve and recover, the
//! delegated leader transfer, and what leaving takes with it.

use super::*;

/// The `create_clan` bypass: Java's guard matrix (SM ids in `ClanTable.
/// createClan` order), then the success path — clan registered + persisted,
/// leader flags/privileges set, the pledge-window packet trio + SM 189, and
/// duplicate-name/already-in-clan rejects afterward.
#[test]
fn clan_create_guards_and_success() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);

    let create = |world: &mut World, client: u32, name: &str| {
        handle_request_bypass_to_server(
            world,
            client,
            &bypass_body(&format!("npc_{NPC_OID}_create_clan {name}")),
        );
    };

    // Level < 10.
    create(&mut world, 1, "Myclan");
    let pkts = drain(&mut a_rx);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOU_DO_NOT_MEET_THE_CRITERIA_IN_ORDER_TO_CREATE_A_CLAN
    ));

    world.player_mut(3001).level = 10;

    // Name with a space arrives as two tokens → invalid.
    create(&mut world, 1, "My clan");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::CLAN_NAME_IS_INVALID
    ));
    // Non-alphanumeric.
    create(&mut world, 1, "Cl@n");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::CLAN_NAME_IS_INVALID
    ));
    // Too short / too long.
    create(&mut world, 1, "C");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::CLAN_NAME_IS_INVALID
    ));
    create(&mut world, 1, "Averyveryverylongclanname");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::CLAN_NAME_S_LENGTH_IS_INCORRECT
    ));
    // Recreate cooldown.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .clan_create_expiry_time = i64::MAX;
    create(&mut world, 1, "Myclan");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_MUST_WAIT_10_DAYS_BEFORE_CREATING_A_NEW_CLAN
    ));
    world.player_mut(3001).clan_create_expiry_time = 0;

    // Success.
    world.id_pool = 0x3000_0000..0x3000_0100;
    drain_db(&mut db_rx);
    create(&mut world, 1, "Myclan");
    let pkts = drain(&mut a_rx);
    let p = world.player(3001);
    let clan_id = p.clan_id;
    assert_ne!(clan_id, 0);
    assert!(p.clan_leader);
    assert_eq!(p.clan_privs, model::clan::ALL_CLAN_PRIVILEGES);
    let clan = &world.clans[&clan_id];
    assert_eq!(
        (clan.name.as_str(), clan.leader_id, clan.members.len()),
        ("Myclan", 3001, 1)
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_INFO_UPDATE)
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL)
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE)
    );
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOUR_CLAN_HAS_BEEN_CREATED
    ));
    assert!(
        pkts.iter().any(|p| p[0] == 0x32),
        "fresh UserInfo with the clan id"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(
        |c| matches!(c, db::DbCommand::InsertClan { name, leader_id: 3001, .. } if name == "Myclan")
    ));
    assert!(cmds.iter().any(
        |c| matches!(c, db::DbCommand::UpdateCharClan { char_id: 3001, clan_privs, .. }
        if *clan_privs == model::clan::ALL_CLAN_PRIVILEGES)
    ));

    // Already in a clan.
    create(&mut world, 1, "Another");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_HAVE_FAILED_TO_CREATE_A_CLAN
    ));

    // Second player: the name is taken (case-insensitive).
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    world.player_mut(3002).level = 10;
    create(&mut world, 2, "MYCLAN");
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::S1_ALREADY_EXISTS
    ));
}

/// ClanMaster dialog navigation: `Quest ClanMaster <page>` events render
/// the page (bare bypass resolved through `LastFolkNpc`), with the
/// leader-required remap for non-leaders.
#[test]
fn clan_master_dialog_gates_on_leadership() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    // Click the NPC so LastFolkNpc resolves the bare Quest bypasses.
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);

    let page = |name: &str| {
        dist_page(
            &format!("data/scripts/village_master/ClanMaster/{name}"),
            NPC_OID,
        )
    };

    // Talk → the root menu (ClanMaster id -1 ⇒ plain NpcHtmlMessage).
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script ClanMaster"));
    let pkts = drain(&mut rx);
    let html = pkts
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("root menu html");
    assert_eq!(html, page("9000-01.htm"));

    // Leader-gated page as a non-leader → the -no variant.
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script ClanMaster 9000-04.htm"));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("gated html");
    assert_eq!(html, page("9000-04-no.htm"));

    // As a leader → the real page.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .clan_leader = true;
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script ClanMaster 9000-04.htm"));
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("leader html");
    assert_eq!(html, page("9000-04.htm"));
}

/// **The Salvation roster is one packet for the whole clan.** Every member is
/// listed in `PledgeShowMemberListAll` with the unit, sex, race and sponsor
/// fields zeroed; each member outside the main pledge then follows as a
/// `PledgeShowMemberListUpdate` carrying their unit (Java `sendAllTo`).
#[test]
fn the_roster_lists_everyone_then_updates_the_unit_members() {
    use commons::network::PacketReader;

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let clan_id = 5001;
    let mut guard = clan_member_p(3002);
    guard.pledge_type = 100;
    guard.sex = 1;
    let mut clan = test_clan(clan_id, 3001);
    clan.members = vec![clan_member_p(3001), guard];
    world.clans.insert(clan_id, clan);

    let packets = crate::game_loop::clans::roster::pledge_show_member_list_send_all(
        world.server_id(),
        world.clans.get(&clan_id).unwrap(),
        crate::game_loop::clans::pledge_standing(&world, clan_id),
        &world.clients,
    );
    assert_eq!(
        packets.len(),
        2,
        "the roster, then the royal guard's update"
    );

    let mut r = PacketReader::new(&packets[0][1..]);
    assert_eq!(r.read_i32().unwrap(), 0, "isSubPledge is always 0");
    assert_eq!(r.read_i32().unwrap(), clan_id);
    r.read_i32().unwrap(); // server id
    assert_eq!(r.read_i32().unwrap(), 0, "no unit id");
    assert_eq!(r.read_string().unwrap(), "Clan5001");
    r.read_string().unwrap(); // leader
    for _ in 0..11 {
        r.read_i32().unwrap(); // crest … ally id
    }
    r.read_string().unwrap(); // ally name
    for _ in 0..3 {
        r.read_i32().unwrap();
    }
    assert_eq!(r.read_i32().unwrap(), 2, "both units in one list");
    for (name, online) in [("P3001", 3001), ("P3002", 0)] {
        assert_eq!(r.read_string().unwrap(), name);
        r.read_i32().unwrap(); // level
        r.read_i32().unwrap(); // class
        assert_eq!(r.read_i32().unwrap(), 0, "sex");
        assert_eq!(r.read_i32().unwrap(), 0, "race");
        assert_eq!(r.read_i32().unwrap(), online);
        assert_eq!(r.read_i32().unwrap(), 0);
        assert_eq!(r.read_u8().unwrap(), 0);
    }
    assert_eq!(r.remaining(), 0);

    let mut r = PacketReader::new(&packets[1][1..]);
    assert_eq!(r.read_string().unwrap(), "P3002");
    r.read_i32().unwrap();
    r.read_i32().unwrap();
    assert_eq!(r.read_i32().unwrap(), 0);
    assert_eq!(r.read_i32().unwrap(), 0);
    assert_eq!(r.read_i32().unwrap(), 0, "offline");
    assert_eq!(r.read_i32().unwrap(), 100, "the unit");
    drain(&mut a_rx);
}

/// Clan roster notifications + clan chat: enter-world sends the pledge
/// window to the member and the online ping to the rest; clan chat reaches
/// every online member; leaving pings offline; the clanless get SM 4202.
#[test]
fn clan_roster_notifications_and_chat() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    // A clan with A (leader, online) and B — installed directly; invites
    // are deferred past G11.
    let clan_id = 5000;
    world.clans.insert(
        clan_id,
        Clan {
            members: vec![clan_member_p(3001), clan_member_p(3002)],
            ..test_clan(clan_id, 3001)
        },
    );
    for oid in [3001, 3002] {
        world.player_mut(oid).clan_id = clan_id;
    }

    // B "enters world": pledge window to B, online ping to A.
    clans::on_enter_world(&mut world, 2, 3002);
    let b_pkts = drain(&mut b_rx);
    assert!(
        b_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL)
    );
    let a_pkts = drain(&mut a_rx);
    let upd = a_pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE)
        .expect("online ping to A");
    let mut r = commons::network::PacketReader::new(&upd[1..]);
    assert_eq!(r.read_string().unwrap(), "P3002");
    // `notifyClanMembers`: "Clan member $s1 has logged into game." to A only.
    let login_sm = |p: &Vec<u8>| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && sm_id(p) == server_packets::sm_ids::CLAN_MEMBER_S1_HAS_LOGGED_INTO_GAME
    };
    assert!(a_pkts.iter().any(login_sm), "A hears B log in");
    assert!(!b_pkts.iter().any(login_sm), "B is not told of itself");
    // `ExPledgeCount(clan)`: the online count, to both.
    for pkts in [&a_pkts, &b_pkts] {
        let count = pkts
            .iter()
            .find(|p| {
                p[0] == server_packets::opcodes::EX
                    && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_PLEDGE_COUNT
            })
            .expect("ExPledgeCount");
        assert_eq!(
            i32::from_le_bytes([count[3], count[4], count[5], count[6]]),
            2
        );
    }

    // Clan chat from A reaches both.
    chat::handle_say2(
        &mut world,
        1,
        &say2_body("hail", data::enums::ChatType::Clan.client_id(), None),
    );
    assert!(
        drain(&mut a_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2)
    );
    assert!(
        drain(&mut b_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2)
    );

    // A clanless player gets SM 4202.
    let mut c_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    chat::handle_say2(
        &mut world,
        3,
        &say2_body("hail", data::enums::ChatType::Clan.client_id(), None),
    );
    assert!(has_sm(
        &drain(&mut c_rx),
        server_packets::sm_ids::YOU_ARE_NOT_IN_A_CLAN
    ));

    // B leaves the world: offline ping to A.
    store_and_remove_player(&mut world, 3002);
    let a_pkts = drain(&mut a_rx);
    let upd = a_pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE)
        .expect("offline ping to A");
    // Online-status byte is the packet tail.
    assert_eq!(*upd.last().unwrap(), 0, "offline");
    // `deleteMe` → `ExPledgeCount(clan)`: A alone is online now.
    let count = a_pkts
        .iter()
        .find(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_PLEDGE_COUNT
        })
        .expect("ExPledgeCount on logout");
    assert_eq!(
        i32::from_le_bytes([count[3], count[4], count[5], count[6]]),
        1
    );
}

/// A (3001) leads clan 5000, B (3002) has no clan, C (3003) is a plain member
/// of clan 5001. Their queues are empty.
fn inviting() -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 3]) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut rxs = [1, 2, 3].map(|n| ingame_player(&mut world, n, 3000 + n as i32, 0, 0, 0));
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3004, 3003]);
    drain_db(&mut db_rx);
    for rx in &mut rxs {
        drain(rx);
    }
    (world, db_rx, rxs)
}

/// The refusals of an invite (Java `checkClanJoinCondition` order).
#[test]
fn clan_invite_guards() {
    use server_packets::sm_ids as sm;
    type SetUp = fn(&mut World);
    let nothing: SetUp = |_| {};
    let cases: [(&str, u32, i32, SetUp, i16); 7] = [
        (
            "not an online player",
            1,
            9999,
            nothing,
            sm::YOU_HAVE_INVITED_THE_WRONG_TARGET,
        ),
        (
            "oneself",
            1,
            3001,
            nothing,
            sm::YOU_CANNOT_ASK_YOURSELF_TO_APPLY_TO_A_CLAN,
        ),
        (
            "no CL_JOIN_CLAN privilege",
            3,
            3002,
            nothing,
            sm::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
        ),
        (
            "already in a clan",
            1,
            3003,
            nothing,
            sm::S1_IS_ALREADY_A_MEMBER_OF_ANOTHER_CLAN,
        ),
        (
            "the target's rejoin penalty",
            1,
            3002,
            |world| world.player_mut(3002).clan_join_expiry_time = i64::MAX,
            sm::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN,
        ),
        (
            "the clan's penalty after an oust",
            1,
            3002,
            |world| world.clans.get_mut(&5000).unwrap().char_penalty_expiry_time = i64::MAX,
            sm::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER,
        ),
        (
            "a full clan: 15 in the main pledge at level 1",
            1,
            3002,
            |world| pad_clan(world, 5000, 15),
            sm::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME,
        ),
    ];
    for (label, client, target, set_up, expected) in cases {
        let (mut world, _db_rx, mut rxs) = inviting();
        set_up(&mut world);
        clans::handle_request_join_pledge(&mut world, client, &invite_body(target, 0));
        let pkts = drain(&mut rxs[client as usize - 1]);
        assert!(has_sm(&pkts, expected), "{label}");
        assert!(
            crate::game_loop::party::partner_request(&world, 3000 + client as i32).is_none(),
            "{label}: nobody was asked"
        );
    }
}

/// An invite asks the target and holds both sides busy; a "no" tells both and
/// frees them.
#[test]
fn a_declined_clan_invite_frees_both_sides() {
    use crate::game_loop::party::partner_request;
    let (mut world, _db_rx, [mut a_rx, mut b_rx, _c_rx]) = inviting();
    clans::handle_request_join_pledge(&mut world, 1, &invite_body(3002, 0));
    assert!(has_opcode(
        &drain(&mut b_rx),
        server_packets::opcodes::ASK_JOIN_PLEDGE
    ));
    assert!(partner_request(&world, 3001).is_some());
    assert!(partner_request(&world, 3002).is_some());

    // A second invite while the slot is busy → "on another task".
    clans::handle_request_join_pledge(&mut world, 1, &invite_body(3002, 0));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER
    ));

    clans::handle_request_answer_join_pledge(&mut world, 2, &int_body(0));
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOU_DIDN_T_RESPOND_TO_S1_S_INVITATION_JOINING_HAS_BEEN_CANCELLED
    ));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED
    ));
    assert!(partner_request(&world, 3001).is_none());
    assert!(partner_request(&world, 3002).is_none());
}

/// The accept burst: JoinPledge + roster + info/count broadcasts + SMs +
/// persistence.
#[test]
fn an_accepted_clan_invite_joins_and_tells_both_sides() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx, _c_rx]) = inviting();
    clans::handle_request_join_pledge(&mut world, 1, &invite_body(3002, 0));
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain_db(&mut db_rx);
    clans::handle_request_answer_join_pledge(&mut world, 2, &int_body(1));

    let b = world.player(3002);
    assert_eq!((b.clan_id, b.clan_privs, b.clan_leader), (5000, 0, false));
    assert!(world.clans[&5000].member(3002).is_some());
    let b_pkts = drain(&mut b_rx);
    assert!(
        b_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::JOIN_PLEDGE)
    );
    assert!(
        b_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL)
    );
    let b_sms = ids_after_opcode(&b_pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(b_sms.contains(&server_packets::sm_ids::ENTERED_THE_CLAN));
    assert!(b_sms.contains(&server_packets::sm_ids::S1_HAS_JOINED_THE_CLAN));
    let a_pkts = drain(&mut a_rx);
    assert!(
        a_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ADD)
    );
    assert!(
        a_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_INFO_UPDATE)
    );
    assert!(has_sm(
        &a_pkts,
        server_packets::sm_ids::S1_HAS_JOINED_THE_CLAN
    ));
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateCharClan {
            char_id: 3002,
            clan_id: 5000,
            clan_privs: 0
        }
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateCharClanJoinExpiry {
            char_id: 3002,
            expiry: 0
        }
    )));
}

/// Withdraw and oust: the leader/combat/membership guards, the rejoin penalty
/// on the leaver, and the clan-side invite penalty on an oust.
#[test]
fn clan_withdraw_and_oust() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    drain_db(&mut db_rx);

    // Clanless player withdrawing.
    let mut c_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    clans::handle_request_withdrawal_pledge(&mut world, 3);
    assert!(has_sm(
        &drain(&mut c_rx),
        server_packets::sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION
    ));

    // The leader cannot withdraw.
    clans::handle_request_withdrawal_pledge(&mut world, 1);
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::A_CLAN_LEADER_CANNOT_WITHDRAW_FROM_THEIR_OWN_CLAN
    ));

    // A member in combat cannot withdraw / be dismissed.
    combat::refresh_attack_stance(&mut world, 3002);
    clans::handle_request_withdrawal_pledge(&mut world, 2);
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOU_CANNOT_LEAVE_A_CLAN_WHILE_ENGAGED_IN_COMBAT
    ));
    clans::handle_request_oust_pledge_member(&mut world, 1, &name_body("P3002"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::A_CLAN_MEMBER_MAY_NOT_BE_DISMISSED_DURING_COMBAT
    ));
    world.tick += 10_000; // combat stance expires

    // Self-oust.
    clans::handle_request_oust_pledge_member(&mut world, 1, &name_body("P3001"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_CANNOT_DISMISS_YOURSELF
    ));

    // Withdraw: penalty stamped, roster shrinks, both sides messaged.
    clans::handle_request_withdrawal_pledge(&mut world, 2);
    let b = world.player(3002);
    assert_eq!(b.clan_id, 0);
    assert!(b.clan_join_expiry_time > 0, "rejoin penalty stamped");
    assert!(world.clans[&5000].member(3002).is_none());
    let b_pkts = drain(&mut b_rx);
    assert!(
        b_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL)
    );
    let b_sms = ids_after_opcode(&b_pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(b_sms.contains(&server_packets::sm_ids::YOU_HAVE_LEFT_THE_CLAN));
    assert!(b_sms.contains(
        &server_packets::sm_ids::AFTER_LEAVING_OR_HAVING_BEEN_DISMISSED_FROM_A_CLAN_YOU_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_JOINING_ANOTHER_CLAN
    ));
    let a_pkts = drain(&mut a_rx);
    assert!(has_sm(
        &a_pkts,
        server_packets::sm_ids::S1_HAS_WITHDRAWN_FROM_THE_CLAN
    ));
    assert!(
        a_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE)
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::RemoveClanMember { char_id: 3002, .. }))
    );

    // Oust an offline member: roster row goes, the clan takes the invite
    // penalty, the DB reset covers the offline character.
    world
        .clans
        .get_mut(&5000)
        .unwrap()
        .members
        .push(clan_member_p(3005));
    clans::handle_request_oust_pledge_member(&mut world, 1, &name_body("P3005"));
    assert!(world.clans[&5000].member(3005).is_none());
    assert!(
        world.clans[&5000].char_penalty_expiry_time > 0,
        "clan invite penalty stamped"
    );
    let a_sms = ids_after_opcode(&drain(&mut a_rx), server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(a_sms.contains(&server_packets::sm_ids::S1_HAS_BEEN_DISMISSED));
    assert!(
        a_sms.contains(&server_packets::sm_ids::YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN_MEMBER)
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::RemoveClanMember { char_id: 3005, .. }))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::UpdateClanPenalties { clan_id: 5000, .. }))
    );
}

/// Village-master dissolve/recover: the leader gate, the 7-day stamp, the
/// double-request reject, recover zeroing the stamp (the scheduled task then
/// no-ops), and the actual destruction when the stamp comes due.
#[test]
fn clan_dissolve_and_recover() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    drain_db(&mut db_rx);

    let bypass = |world: &mut World, client: u32, verb: &str| {
        handle_request_bypass_to_server(
            world,
            client,
            &bypass_body(&format!("npc_{NPC_OID}_{verb}")),
        );
    };

    // A non-leader asking for dissolution.
    bypass(&mut world, 2, "dissolve_clan");
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
    ));

    // The leader: stamp + persistence + the scheduled removal armed.
    bypass(&mut world, 1, "dissolve_clan");
    assert!(world.clans[&5000].dissolving_expiry_time > 0);
    assert!(drain_db(&mut db_rx)
        .iter()
        .any(|c| matches!(c, db::DbCommand::UpdateClanPenalties { clan_id: 5000, dissolving_expiry_time, .. }
            if *dissolving_expiry_time > 0)));

    // Asking again while pending.
    bypass(&mut world, 1, "dissolve_clan");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_HAVE_ALREADY_REQUESTED_THE_DISSOLUTION_OF_YOUR_CLAN
    ));

    // Recover: the stamp is zeroed and a firing task no-ops.
    bypass(&mut world, 1, "recover_clan");
    assert_eq!(world.clans[&5000].dissolving_expiry_time, 0);
    clans::handle_clan_dissolve_task(&mut world, 5000);
    assert!(
        world.clans.contains_key(&5000),
        "recovered clan survives the stale task"
    );

    // A due stamp destroys the clan (members reset, windows closed).
    world.clans.get_mut(&5000).unwrap().dissolving_expiry_time = 1;
    drain(&mut a_rx);
    drain(&mut b_rx);
    clans::handle_clan_dissolve_task(&mut world, 5000);
    assert!(!world.clans.contains_key(&5000));
    assert_eq!(world.player(3001).clan_id, 0);
    assert_eq!(world.player(3002).clan_id, 0);
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::CLAN_HAS_DISPERSED
    ));
    assert!(
        drain(&mut b_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_DELETE_ALL)
    );
}

// --- G18 slice 2: clan level-up + pledge skill learning ---

/// The delegated leader transfer: stamp + persist + confirmation htmls;
/// a second request answers in-progress; cancel zeroes the stamp.
#[test]
fn delegated_leader_transfer() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002, 3003]);
    drain_db(&mut db_rx);
    let shows = |out: &[Vec<u8>], file: &str| {
        let page = dist_page(
            &format!("data/scripts/village_master/ClanMaster/{file}"),
            NPC_OID,
        );
        out.iter()
            .any(|p| decode_npc_html(p).as_deref() == Some(page.as_str()))
    };

    let bypass = |world: &mut World, client: u32, cmd: &str| {
        handle_request_bypass_to_server(
            world,
            client,
            &bypass_body(&format!("npc_{NPC_OID}_{cmd}")),
        );
    };

    // No name: asked for one, before even the leader check.
    drain(&mut b_rx);
    clans::handle_change_clan_leader(&mut world, 2, 3002, 0, "");
    assert_eq!(
        ids_after_opcode(&drain(&mut b_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        [server_packets::sm_ids::PLEASE_CREATE_YOUR_CLAN_NAME]
    );

    // Non-leader.
    bypass(&mut world, 2, "change_clan_leader P3001");
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
    ));

    // Unknown member.
    bypass(&mut world, 1, "change_clan_leader Nobody");
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::S1_DOES_NOT_EXIST
    ));

    // Success: stamp + persist + html.
    bypass(&mut world, 1, "change_clan_leader P3002");
    assert_eq!(world.clans[&5000].new_leader_id, 3002);
    assert!(shows(&drain(&mut a_rx), "9000-07-success.htm"));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanNewLeader {
            clan_id: 5000,
            new_leader_id: 3002
        }
    )));

    // Another successor while one is pending → in-progress page, stamp
    // unchanged.
    bypass(&mut world, 1, "change_clan_leader P3003");
    assert_eq!(world.clans[&5000].new_leader_id, 3002);
    assert!(shows(&drain(&mut a_rx), "9000-07-in-progress.htm"));
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateClanNewLeader { .. }))
    );

    // Cancel zeroes the stamp.
    bypass(&mut world, 1, "cancel_clan_leader_change");
    assert_eq!(world.clans[&5000].new_leader_id, 0);
    assert!(shows(&drain(&mut a_rx), "9000-07-canceled.htm"));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanNewLeader {
            clan_id: 5000,
            new_leader_id: 0
        }
    )));
}

// --- G18 slice 4: clan wars ---

/// `Clan.removeClanMember`: `if (!player.isNoble()) player.setTitle("")`.
///
/// A noble's title is their own standing, not the clan's, so it outlives the
/// clan. The single-member leave path already honoured this; the **dissolve**
/// path stripped every ex-member's title unconditionally, which is what this
/// pins — both directions in one test so a blanket "never clear" would fail too.
#[test]
fn dissolving_a_clan_spares_a_nobles_title() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3101, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3102, 0, 0, 0);
    install_clan(&mut world, 5100, &[3101, 3102]);
    drain_db(&mut db_rx);

    for (oid, noble) in [(3101, true), (3102, false)] {
        let p = world.player_mut(oid);
        p.is_noble = noble;
        p.title = "Titled".to_string();
    }

    world.clans.get_mut(&5100).unwrap().dissolving_expiry_time = 1;
    clans::handle_clan_dissolve_task(&mut world, 5100);

    assert_eq!(
        world.player(3101).title,
        "Titled",
        "a noble keeps their title through the clan dissolving"
    );
    assert_eq!(
        world.player(3102).title,
        "",
        "a non-noble still loses theirs"
    );
}

// ---------------------------------------------------------------------------
// Castle circlets (G24) — `CastleManager.removeCirclet`
// ---------------------------------------------------------------------------

/// Gludio's circlet, from Java's `_castleCirclets` table (index 1).
const GLUDIO_CIRCLET: i32 = 6838;

/// **Leaving a castle-owning clan costs you the circlet** (Java
/// `Clan.removeClanMember` → `removeCirclet(exMember, getCastleId())`, gated on
/// `RemoveCastleCirclets`). A clan without a castle has id 0, which maps to no
/// circlet: the leaver keeps one from elsewhere.
#[test]
fn leaving_a_castle_owning_clan_takes_the_circlet() {
    for (label, remove, castle_id, left) in [
        ("leaves with the clan", true, 1, 0),
        ("kept with the config off", false, 1, 1),
        ("no castle, nothing taken", true, 0, 1),
    ] {
        let (mut world, ..) = quest_test_world();
        world.cfg.character.remove_castle_circlets = remove;
        let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        add_quest_items(&mut world, &[(GLUDIO_CIRCLET, "Circlet of Gludio", false)]);
        inventory::add_inventory_item(&mut world, 3001, GLUDIO_CIRCLET, 1);
        let clan = Clan {
            castle_id,
            members: vec![clan_member_p(3001)],
            ..test_clan(700, 3001)
        };
        world.clans.insert(700, clan);
        assert_eq!(item_count(&world, 3001, GLUDIO_CIRCLET), 1, "{label}");

        clans::remove_clan_member(&mut world, 700, 3001, 0);
        assert!(world.clans[&700].member(3001).is_none(), "{label}: left");
        assert_eq!(item_count(&world, 3001, GLUDIO_CIRCLET), left, "{label}");
    }
}

/// `_castleCirclets`: one circlet for each of the nine castles, none for id 0
/// or past the end, as Java's bounds check has it.
#[test]
fn every_castle_has_a_circlet_of_its_own() {
    use crate::game_loop::siege::treasury::circlet_of;
    assert_eq!(circlet_of(0), 0, "no castle, no circlet");
    assert_eq!(circlet_of(1), GLUDIO_CIRCLET);
    assert_eq!(circlet_of(10), 0, "out of range");
    let mut ids: Vec<i32> = (1..=9).map(circlet_of).collect();
    assert!(ids.iter().all(|&i| i != 0), "every castle has one: {ids:?}");
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 9, "and they are distinct: {ids:?}");
}

/// **The pledge windows carry the clan's castle, hall and war state** (Java
/// `getCastleId`, `getHideoutId`, `isAtWar`), not hard zeros.
#[test]
fn pledge_info_reports_residences_and_war() {
    use commons::network::PacketReader;

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let clan_id = 5002;
    let mut clan = test_clan(clan_id, 3001);
    clan.castle_id = 3;
    world.clans.insert(clan_id, clan);
    world.clan_halls.insert(36, hall(36, clan_id, (0, 0, 0)));
    world.clan_wars.push(data::model::clan::ClanWar::new(
        clan_id,
        5003,
        data::model::clan::ClanWarState::Declaration,
        0,
    ));

    let standing = crate::game_loop::clans::pledge_standing(&world, clan_id);
    let info = server_packets::pledge_show_info_update(
        world.server_id(),
        world.clans.get(&clan_id).unwrap(),
        standing,
    );
    let mut r = PacketReader::new(&info[1..]);
    for _ in 0..4 {
        r.read_i32().unwrap(); // id, server, crest, level
    }
    assert_eq!(r.read_i32().unwrap(), 3, "castle");
    r.read_i32().unwrap();
    assert_eq!(r.read_i32().unwrap(), 36, "hideout");
    for _ in 0..6 {
        r.read_i32().unwrap(); // fort, rank, reputation, 0, 0, ally
    }
    r.read_string().unwrap();
    r.read_i32().unwrap(); // ally crest
    assert_eq!(r.read_i32().unwrap(), 1, "at war");
}

fn ask_by_name_body(name: &str, pledge_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(pledge_type);
    w.into_bytes()
}

/// `RequestClanAskJoinByName` (R12): an unknown name answers through the join
/// condition (wrong target), an online name gets the same `AskJoinPledge` as
/// an invite by object id.
#[test]
fn clan_invite_by_name() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    drain_db(&mut db_rx);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        1,
        network::client_packets::ex_opcodes::REQUEST_CLAN_ASK_JOIN_BY_NAME,
        &ask_by_name_body("Nobody", 0),
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_HAVE_INVITED_THE_WRONG_TARGET
    ));

    send_ex(
        &mut world,
        1,
        network::client_packets::ex_opcodes::REQUEST_CLAN_ASK_JOIN_BY_NAME,
        &ask_by_name_body("P3002", 0),
    );
    assert!(has_opcode(
        &drain(&mut b_rx),
        server_packets::opcodes::ASK_JOIN_PLEDGE
    ));
}

/// `Clan.setNewLeader`: the new leader holds `enableAll()` (the 24-bit
/// complete mask, not every bit), the clan window is reset, and the message
/// names the successor from the roster even when he is offline.
#[test]
fn a_leader_handover_resets_the_clan_window_and_names_the_successor() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002, 3009]);
    drain(&mut rx);

    assert!(clans::force_new_leader(&mut world, 5000, 3002));
    assert_eq!(
        world.player(3002).clan_privs,
        model::clan::ALL_CLAN_PRIVILEGES
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.contains(&server_packets::pledge_show_member_list_delete_all()),
        "broadcastClanStatus"
    );

    drain(&mut rx);
    assert!(clans::force_new_leader(&mut world, 5000, 3009));
    let named = drain(&mut rx).into_iter().any(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && i16::from_le_bytes([p[1], p[2]])
                == server_packets::sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1
            && contains_utf16(&p, "P3009")
    });
    assert!(named, "the offline successor is named");
}

/// `AltClanLeaderInstantActivation`: the village master hands the clan over
/// at once instead of stamping a nominee.
#[test]
fn instant_activation_hands_the_clan_over_at_once() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.cfg.character.alt_clan_leader_instant_activation = true;
    clans::handle_change_clan_leader(&mut world, 1, 3001, 0, "P3002");
    let clan = &world.clans[&5000];
    assert_eq!(clan.leader_id, 3002);
    assert_eq!(clan.new_leader_id, 0);
    assert!(world.player(3002).clan_leader);
}
