use super::*;

/// Below clan level 4 everyone has pledge class 1, the leader outranks members
/// from level 4, and levels 12-15 share level 11's row.
#[test]
fn pledge_class_table_matches_calculate_pledge_class() {
    use model::clan::{SUBUNIT_KNIGHT1, SUBUNIT_KNIGHT2, SubPledge};
    const LEADER: i32 = 10;
    const MEMBER: i32 = 20;
    const KNIGHT: i32 = 30;
    const CAPTAIN: i32 = 40;
    let mut clan = test_clan(1, LEADER);
    clan.members = [LEADER, MEMBER, KNIGHT, CAPTAIN]
        .map(clan_member_p)
        .to_vec();
    clan.members[2].pledge_type = SUBUNIT_KNIGHT1;
    clan.sub_pledges.insert(
        SUBUNIT_KNIGHT2,
        SubPledge {
            id: SUBUNIT_KNIGHT2,
            name: "K".into(),
            leader_id: CAPTAIN,
        },
    );
    for (levels, leader, member) in [
        (0..=3, 1, 1),
        (4..=4, 3, 0),
        (5..=5, 4, 2),
        (6..=6, 5, 3),
        (7..=7, 7, 4),
        (8..=8, 8, 5),
        (9..=9, 9, 6),
        (10..=10, 10, 7),
        (11..=15, 11, 8),
    ] {
        for level in levels {
            clan.level = level;
            assert_eq!(clan.pledge_class_of(LEADER), leader, "leader at {level}");
            assert_eq!(clan.pledge_class_of(MEMBER), member, "member at {level}");
        }
    }
    // Level 6 has no knights: a knight keeps 0 and a captain reads as a member.
    for (levels, knight, captain) in [(6..=6, 0, 3), (12..=15, 6, 9)] {
        for level in levels {
            clan.level = level;
            assert_eq!(clan.pledge_class_of(KNIGHT), knight, "knight at {level}");
            assert_eq!(clan.pledge_class_of(CAPTAIN), captain, "captain at {level}");
        }
    }
}

/// A clan level change leaves the leader's `pledge_class` alone and sends no
/// `UserInfo`: the new crown shows at the next login.
#[test]
fn set_clan_level_leaves_member_pledge_class_alone() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    world.player_mut(3001).level = 10;
    world.id_pool = 0x3000_0000..0x3000_0100;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_create_clan Myclan")),
    );
    let clan_id = world.player(3001).clan_id;
    assert_eq!(world.player(3001).pledge_class, 1);
    drain(&mut a_rx);

    clans::set_clan_level(&mut world, clan_id, 5);
    assert_eq!(
        world.player(3001).pledge_class,
        1,
        "no recompute on the level change"
    );
    let pkts = drain(&mut a_rx);
    assert!(
        !pkts.iter().any(|p| p[0] == 0x32),
        "no UserInfo on the level change"
    );
}

const ADVENT_CLAN: i32 = 0x3000_0001;

fn clan_with_advent() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, ..) = quest_test_world();
    world
        .data
        .skill_data
        .insert_for_test(clan_advent_test_skill());
    let rxs = [(1, 3001), (2, 3002)].map(|(n, oid)| ingame_player(&mut world, n, oid, 0, 0, 0));
    world.clans.insert(
        ADVENT_CLAN,
        Clan {
            level: 1,
            members: vec![clan_member_p(3001), clan_member_p(3002)],
            ..test_clan(ADVENT_CLAN, 3001)
        },
    );
    for oid in [3001, 3002] {
        world.player_mut(oid).clan_id = ADVENT_CLAN;
    }
    (world, rxs)
}

fn has_advent(world: &World, oid: i32) -> bool {
    has_buff(world, oid, 19009)
}

#[test]
fn clan_advent_aura_tracks_leader_online_state() {
    let (mut world, _rxs) = clan_with_advent();

    clans::on_enter_world(&mut world, 1, 3001);
    assert!(
        has_advent(&world, 3001),
        "leader gets Clan Advent on their own login"
    );
    assert!(
        has_advent(&world, 3002),
        "online member gets Clan Advent when the leader logs in"
    );

    clans::on_leave_world(&mut world, 3001, ADVENT_CLAN);
    assert!(
        !has_advent(&world, 3002),
        "Clan Advent removed when the leader logs out"
    );

    world.clients.remove(&1);
    world.objects.despawn(&3001);
    clans::on_enter_world(&mut world, 2, 3002);
    assert!(
        !has_advent(&world, 3002),
        "no aura while the leader is offline"
    );
}

#[test]
fn the_profession_change_listener_honours_javas_leader_gate() {
    let (mut world, _rxs) = clan_with_advent();
    let relight =
        |world: &mut World, oid: i32| reapply_clan_advent_on_profession_change(world, oid);

    assert!(!has_advent(&world, 3002), "starts without it");
    relight(&mut world, 3002);
    assert!(
        has_advent(&world, 3002),
        "re-lit while the leader is online"
    );

    clans::remove_clan_advent(&mut world, 3002);
    world.clients.remove(&1);
    world.objects.despawn(&3001);
    relight(&mut world, 3002);
    assert!(
        !has_advent(&world, 3002),
        "no re-light for a member while the leader is offline"
    );

    // The leader always qualifies on a profession change, with no online check.
    let _c = ingame_player(&mut world, 3, 3001, 0, 0, 0);
    world.player_mut(3001).clan_id = ADVENT_CLAN;
    relight(&mut world, 3001);
    assert!(has_advent(&world, 3001), "the leader re-lights their own");
}

#[test]
fn clan_level_up_ladder() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) = clan_of_two(3002);
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    world.clans.get_mut(&5000).unwrap().level = 0;

    let bypass = |world: &mut World, client: u32| {
        handle_request_bypass_to_server(
            world,
            client,
            &bypass_body(&format!("npc_{NPC_OID}_increase_clan_level")),
        );
    };

    bypass(&mut world, 2);
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT
    ));

    world.clans.get_mut(&5000).unwrap().dissolving_expiry_time = i64::MAX;
    bypass(&mut world, 1);
    assert!(has_sm(&drain(&mut a_rx), server_packets::sm_ids::AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_YOUR_CLAN_LEVEL_CANNOT_BE_INCREASED));
    world.clans.get_mut(&5000).unwrap().dissolving_expiry_time = 0;

    world.clans.get_mut(&5000).unwrap().reputation_score = 34_999;
    bypass(&mut world, 1);
    assert_eq!(world.clans[&5000].level, 0);
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::THE_CONDITIONS_NECESSARY_TO_INCREASE_THE_CLAN_S_LEVEL_HAVE_NOT_BEEN_MET)
    );

    world.clans.get_mut(&5000).unwrap().reputation_score = 40_000;
    bypass(&mut world, 1);
    assert_eq!(world.clans[&5000].level, 1);
    assert_eq!(world.clans[&5000].reputation_score, 5_000);
    let a_pkts = drain(&mut a_rx);
    let a_sms = ids_after_opcode(&a_pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(a_sms.contains(
        &server_packets::sm_ids::S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION
    ));
    assert!(a_sms.contains(&server_packets::sm_ids::YOUR_CLAN_LEVEL_HAS_RISEN));
    let info = a_pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_SHOW_INFO_UPDATE))
        .expect("ExPledgeShowInfoUpdate");
    let ints: Vec<i32> = info[3..]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(ints, vec![5000, 80_000, 15, 0]);
    assert!(
        a_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "level-up FX"
    );
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::YOUR_CLAN_LEVEL_HAS_RISEN
    ));
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanLevel {
            clan_id: 5000,
            level: 1
        }
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanReputation {
            clan_id: 5000,
            reputation: 5_000
        }
    )));
}

#[test]
fn ex_pledge_level_up_packet() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    {
        let c = world.clans.get_mut(&5000).unwrap();
        c.level = 5;
        c.reputation_score = 1_000_000;
    }
    drain_db(&mut db_rx);
    drain(&mut a_rx);
    send_ex(
        &mut world,
        1,
        network::client_packets::ex_opcodes::EX_PLEDGE_LEVEL_UP,
        &[],
    );
    assert_eq!(world.clans[&5000].level, 6);
    assert_eq!(world.clans[&5000].reputation_score, 35_000);
    let pkts = drain(&mut a_rx);
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
    );

    world.clans.get_mut(&5000).unwrap().level = 15;
    world.clans.get_mut(&5000).unwrap().reputation_score = 100_000_000;
    send_ex(
        &mut world,
        1,
        network::client_packets::ex_opcodes::EX_PLEDGE_LEVEL_UP,
        &[],
    );
    assert_eq!(world.clans[&5000].level, 15);
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::THE_CONDITIONS_NECESSARY_TO_INCREASE_THE_CLAN_S_LEVEL_HAVE_NOT_BEEN_MET)
    );
}

fn pledge_power_body(rank: i32, action: i32, privs: Option<i32>) -> Vec<u8> {
    packet_body(&[&rank, &action, &privs])
}

#[test]
fn rank_privs_edit_and_refresh() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) = clan_of_two(3002);
    world.player_mut(3002).power_grade = 5;
    drain(&mut a_rx);
    drain(&mut b_rx);

    clans::handle_request_pledge_power(&mut world, 2, &pledge_power_body(5, 2, Some(0xFF)));
    assert!(world.clans[&5000].rank_privs.is_empty());
    assert!(
        drain(&mut b_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MANAGE_PLEDGE_POWER)
    );

    // Only the nine ranks are stored, whatever number the client sends.
    drain(&mut a_rx);
    clans::handle_request_pledge_power(&mut world, 1, &pledge_power_body(12, 2, Some(0xFF)));
    assert!(world.clans[&5000].rank_privs.is_empty(), "no rank 12");
    assert!(
        has_opcode(
            &drain(&mut a_rx),
            server_packets::opcodes::MANAGE_PLEDGE_POWER
        ),
        "still answered"
    );

    let privs = model::clan::CL_JOIN_CLAN | model::clan::CL_VIEW_WAREHOUSE;
    clans::handle_request_pledge_power(&mut world, 1, &pledge_power_body(5, 2, Some(privs)));
    assert_eq!(world.clans[&5000].rank_privs_of(5), privs);
    assert_eq!(world.player(3002).clan_privs, privs);
    assert!(drain_db(&mut db_rx)
        .iter()
        .any(|c| matches!(c, db::DbCommand::SaveClanRankPrivs { clan_id: 5000, rank: 5, privs: p } if *p == privs)));
    assert!(
        drain(&mut b_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL)
    );

    clans::handle_request_pledge_power(&mut world, 1, &pledge_power_body(9, 2, Some(-1)));
    assert_eq!(
        world.clans[&5000].rank_privs_of(9),
        model::clan::RANK9_PRIVS_MASK
    );

    clans::handle_request_pledge_power_grade_list(&world, 1);
    let list = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x3D))
        .expect("PledgePowerGradeList");
    assert_eq!(i32::from_le_bytes([list[3], list[4], list[5], list[6]]), 9);
}

fn member_grade_body(name: &str, grade: i32) -> Vec<u8> {
    packet_body(&[&name, &grade])
}

fn member_query_body(name: &str) -> Vec<u8> {
    packet_body(&[&0, &name])
}

#[test]
fn member_power_grade_and_info_panes() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) = clan_of_two(3002);
    world.player_mut(3002).power_grade = 5;

    clans::handle_request_pledge_set_member_power_grade(
        &mut world,
        2,
        &member_grade_body("P3001", 7),
    );
    assert_eq!(world.clans[&5000].member(3001).unwrap().power_grade, 1);

    clans::handle_request_pledge_set_member_power_grade(
        &mut world,
        1,
        &member_grade_body("P3001", 7),
    );
    assert_eq!(world.clans[&5000].member(3001).unwrap().power_grade, 1);

    world
        .clans
        .get_mut(&5000)
        .unwrap()
        .rank_privs
        .insert(4, 0x0A);
    drain(&mut a_rx);
    drain(&mut b_rx);
    clans::handle_request_pledge_set_member_power_grade(
        &mut world,
        1,
        &member_grade_body("P3002", 4),
    );
    assert_eq!(world.clans[&5000].member(3002).unwrap().power_grade, 4);
    let p = world.player(3002);
    assert_eq!((p.power_grade, p.clan_privs), (4, 0x0A));
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::CLAN_MEMBER_C1_S_PRIVILEGE_LEVEL_HAS_BEEN_CHANGED_TO_S2
    ));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateCharPowerGrade {
            char_id: 3002,
            power_grade: 4
        }
    )));

    clans::handle_request_pledge_member_power_info(&world, 1, &member_query_body("P3002"));
    let pkts = drain(&mut a_rx);
    let power = pkts
        .iter()
        .find(|p| is_ex(p, 0x3E))
        .expect("PledgeReceivePowerInfo");
    assert_eq!(
        i32::from_le_bytes([power[3], power[4], power[5], power[6]]),
        4,
        "grade in the pane"
    );
    clans::handle_request_pledge_member_info(&world, 1, &member_query_body("P3002"));
    assert!(drain(&mut a_rx).iter().any(|p| is_ex(p, 0x3F)));
}

/// Privileges come from the rank table on entering the world, never from the
/// stored `clan_privs`; a member's grade defaults to 5.
#[test]
fn enter_world_derives_privs_from_rank_table() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world
        .clans
        .get_mut(&5000)
        .unwrap()
        .rank_privs
        .insert(5, 0x0C);

    {
        let p = world.player_mut(3002);
        p.clan_privs = 999;
        p.power_grade = 0;
        let l = world.player_mut(3001);
        l.clan_privs = 0;
        l.power_grade = 0;
    }
    clans::on_enter_world(&mut world, 1, 3001);
    clans::on_enter_world(&mut world, 2, 3002);
    let l = world.player(3001);
    assert_eq!(
        (l.clan_privs, l.power_grade),
        (model::clan::ALL_CLAN_PRIVILEGES, 1)
    );
    let p = world.player(3002);
    assert_eq!((p.clan_privs, p.power_grade), (0x0C, 5));
}

#[test]
fn an_officer_re_ranks_only_within_their_own_standing() {
    use data::model::clan::{CL_JOIN_CLAN, CL_MANAGE_RANKS, CL_VIEW_WAREHOUSE};

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut o_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let members = [3001, 3002, 3003, 3004];
    install_clan(&mut world, 5000, &members);
    let clan = world.clans.get_mut(&5000).unwrap();
    for (rank, privs) in [
        (2, CL_MANAGE_RANKS | CL_JOIN_CLAN | CL_VIEW_WAREHOUSE),
        (4, CL_JOIN_CLAN),
        (5, CL_MANAGE_RANKS | CL_JOIN_CLAN),
        (6, CL_VIEW_WAREHOUSE),
        (7, CL_JOIN_CLAN),
    ] {
        clan.rank_privs.insert(rank, privs);
    }
    for (member, grade) in clan.members.iter_mut().zip([1, 5, 2, 8]) {
        member.power_grade = grade;
    }
    world.player_mut(3002).clan_privs = CL_MANAGE_RANKS | CL_JOIN_CLAN;
    let set = |world: &mut World, client_id: u32, oid: i32, grade: i32| {
        clans::handle_request_pledge_set_member_power_grade(
            world,
            client_id,
            &member_grade_body(&format!("P{oid}"), grade),
        );
        world.clans[&5000].member(oid).unwrap().power_grade
    };

    drain(&mut o_rx);
    assert_eq!(set(&mut world, 2, 3002, 2), 5, "promoting themselves");
    assert_eq!(
        ids_after_opcode(&drain(&mut o_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        [server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT]
    );
    assert_eq!(set(&mut world, 2, 3004, 4), 8, "a rank above their own");
    assert_eq!(set(&mut world, 2, 3004, 6), 8, "a privilege they lack");
    assert_eq!(set(&mut world, 2, 3003, 7), 2, "a member above them");
    assert_eq!(set(&mut world, 2, 3004, 7), 7, "a lower rank");
    assert_eq!(set(&mut world, 2, 3004, 5), 5, "their own rank");

    assert_eq!(set(&mut world, 1, 3004, 2), 2, "the leader gives any rank");
    assert_eq!(set(&mut world, 1, 3003, 6), 6, "to any member");
    for grade in [0, 10, -1] {
        assert_eq!(set(&mut world, 1, 3003, grade), 6, "no rank {grade}");
    }
}

/// Clan rank is 0 below level 3, else 1 plus the clans above (higher level, or
/// same level with at least as much reputation).
#[test]
fn the_clan_windows_carry_the_clan_rank() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    install_clan(&mut world, 5002, &[3005]);
    install_clan(&mut world, 5003, &[3007]);
    for (cid, level, rep) in [
        (5000, 5, 100),
        (5001, 5, 300),
        (5002, 6, 0),
        (5003, 2, 9999),
    ] {
        let c = world.clans.get_mut(&cid).unwrap();
        c.level = level;
        c.reputation_score = rep;
    }
    assert_eq!(clans::clan_rank(&world, 5002), 1, "the highest level");
    assert_eq!(clans::clan_rank(&world, 5001), 2);
    assert_eq!(
        clans::clan_rank(&world, 5000),
        3,
        "same level, less reputation"
    );
    assert_eq!(clans::clan_rank(&world, 5003), 0, "below level 3");

    // The windows read the cache that `update_clan_ranks` fills.
    clans::update_clan_ranks(&mut world);
    let pkt = server_packets::pledge_show_info_update(
        world.server_id(),
        &world.clans[&5000],
        clans::pledge_standing(&world, 5000),
    );
    // opcode, clan id, server id, crest, level, castle, 0, hideout, fort, rank
    assert_eq!(i32_at(&pkt, 1 + 8 * 4), 3, "PledgeShowInfoUpdate rank");
}

#[test]
fn the_reputation_zero_crossing_is_announced() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().reputation_score = 100;
    drain(&mut rx);

    clans::add_clan_reputation(&mut world, 5000, -200);
    assert!(has_sm(&drain(&mut rx), server_packets::sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED));

    clans::add_clan_reputation(&mut world, 5000, -50);
    assert!(
        !has_sm(&drain(&mut rx), server_packets::sm_ids::SINCE_THE_CLAN_REPUTATION_HAS_DROPPED_BELOW_0_YOUR_CLAN_SKILL_S_WILL_BE_DE_ACTIVATED),
        "already below 0"
    );

    clans::add_clan_reputation(&mut world, 5000, 150);
    assert!(has_sm(&drain(&mut rx), server_packets::sm_ids::CLAN_SKILLS_WILL_NOW_BE_ACTIVATED_SINCE_THE_CLAN_REPUTATION_IS_1_OR_HIGHER));
    assert_eq!(world.clans[&5000].reputation_score, 0);
}

/// A noble holds pledge class 5 at least, a hero 8.
#[test]
fn nobles_and_heroes_keep_their_pledge_class_floor() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.clans.get_mut(&5000).unwrap().level = 2;
    world.player_mut(3002).is_noble = true;
    assert_eq!(clans::pledge_class_in(&world, 5000, 3001), 1);
    assert_eq!(clans::pledge_class_in(&world, 5000, 3002), 5, "noble");
    world.player_mut(3002).is_hero = true;
    assert_eq!(clans::pledge_class_in(&world, 5000, 3002), 8, "hero");
    assert_eq!(clans::pledge_class_in(&world, 0, 3002), 8, "clanless hero");
}
