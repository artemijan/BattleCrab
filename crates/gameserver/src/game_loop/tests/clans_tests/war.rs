use super::*;

fn at_war(
    state: model::clan::ClanWarState,
) -> (World, db::CmdRx, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) = two_clans();
    world
        .clan_wars
        .push(model::clan::ClanWar::new(5000, 5001, state, 1));
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain_db(&mut db_rx);
    (world, db_rx, [a_rx, b_rx])
}

#[test]
fn clan_war_declare_and_mutual() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) = two_clans();
    drain_db(&mut db_rx);

    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::A_CLAN_WAR_CAN_ONLY_BE_DECLARED_IF_THE_CLAN_IS_LEVEL_5_OR_ABOVE_AND_THE_NUMBER_OF_CLAN_MEMBERS_IS_FIFTEEN_OR_GREATER)
    );

    for id in [5000, 5001] {
        world.clans.get_mut(&id).unwrap().level = 5;
        pad_clan(&mut world, id, 15);
    }

    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Ghosts"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::A_CLAN_WAR_CANNOT_BE_DECLARED_AGAINST_A_CLAN_THAT_DOES_NOT_EXIST
    ));

    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5000"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::FOOL_YOU_CANNOT_DECLARE_WAR_AGAINST_YOUR_OWN_CLAN
    ));

    world.clans.get_mut(&5001).unwrap().dissolving_expiry_time = i64::MAX;
    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::A_CLAN_WAR_CAN_NOT_BE_DECLARED_AGAINST_A_CLAN_THAT_IS_BEING_DISSOLVED)
    );
    world.clans.get_mut(&5001).unwrap().dissolving_expiry_time = 0;

    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5001"));
    let war = clans::war_between(&world, 5000, 5001).expect("war created");
    assert_eq!(war.state, model::clan::ClanWarState::BloodDeclaration);
    assert_eq!(war.attacker_id, 5000);
    let a_pkts = drain(&mut a_rx);
    assert!(has_sm(
        &a_pkts,
        server_packets::sm_ids::YOU_HAVE_DECLARED_A_CLAN_WAR_WITH_S1
    ));
    assert!(a_pkts.iter().any(|p| is_ex(p, 0x40)), "war list sent");
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::S1_HAS_DECLARED_A_CLAN_WAR_THE_WAR_WILL_AUTOMATICALLY_START_IF_YOU_KILL_S1_CLAN_MEMBERS_5_TIMES_WITHIN_A_WEEK)
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::SaveClanWar {
            attacker: 5000,
            attacked: 5001,
            state: 1,
            ..
        }
    )));

    assert!(!clans::mutual_war_between(&world, 5000, 5001));
    assert_eq!(
        clans::war_relation_bits(&world, 3001, 3003),
        0x4000,
        "attacker shows the declared sword"
    );
    assert_eq!(
        clans::war_relation_bits(&world, 3003, 3001),
        0,
        "attacked side shows nothing"
    );

    clans::handle_request_start_pledge_war(&mut world, 2, &name_body("Clan5000"));
    let war = clans::war_between(&world, 5000, 5001).expect("war kept");
    assert_eq!(war.state, model::clan::ClanWarState::Mutual);
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::A_CLAN_WAR_WITH_S1_HAS_STARTED_THE_CLAN_THAT_WITHDRAWS_FROM_THE_WAR_FIRST_WILL_LOSE_10_000_CLAN_REPUTATION_ANY_CLAN_THAT_CANCELS_THE_WAR_WILL_BE_UNABLE_TO_DECLARE_A_WAR_FOR_1_WEEK_IF_YOUR_CLAN_MEMBER_IS_KILLED_BY_THE_OTHER_CLAN_XP_DECREASES_BY_1_4_OF_THE_AMOUNT_THAT_DECREASES_IN_THE_HUNTING_GROUND
    ));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::A_CLAN_WAR_WITH_S1_HAS_STARTED_THE_CLAN_THAT_WITHDRAWS_FROM_THE_WAR_FIRST_WILL_LOSE_10_000_CLAN_REPUTATION_ANY_CLAN_THAT_CANCELS_THE_WAR_WILL_BE_UNABLE_TO_DECLARE_A_WAR_FOR_1_WEEK_IF_YOUR_CLAN_MEMBER_IS_KILLED_BY_THE_OTHER_CLAN_XP_DECREASES_BY_1_4_OF_THE_AMOUNT_THAT_DECREASES_IN_THE_HUNTING_GROUND
    ));

    assert!(clans::mutual_war_between(&world, 5000, 5001));
    assert!(pvp::check_if_pvp(&world, 3001, 3003));
    assert!(pvp::is_player_auto_attackable(&world, 3001, 3003));
    assert_eq!(clans::war_relation_bits(&world, 3001, 3003), 0xC000);
    assert_eq!(clans::war_relation_bits(&world, 3003, 3001), 0xC000);

    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(has_sm(&drain(&mut a_rx), server_packets::sm_ids::S1_2));
}

#[test]
fn clan_war_kills_drive_state_and_reputation() {
    let (mut world, mut db_rx, [mut a_rx, mut b_rx]) =
        at_war(model::clan::ClanWarState::BloodDeclaration);

    for _ in 0..4 {
        clans::clan_war_on_kill(&mut world, 3003, 3001);
    }
    let war = clans::war_between(&world, 5000, 5001).unwrap();
    assert_eq!(
        (war.state, war.attacked_kills),
        (model::clan::ClanWarState::BloodDeclaration, 4)
    );
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::A_CLAN_MEMBER_OF_S1_WAS_KILLED_BY_YOUR_CLAN_MEMBER_IF_YOUR_CLAN_KILLS_S2_MEMBERS_OF_CLAN_S1_A_CLAN_WAR_WITH_CLAN_S1_WILL_START)
    );

    clans::clan_war_on_kill(&mut world, 3003, 3001);
    assert_eq!(
        clans::war_between(&world, 5000, 5001).unwrap().state,
        model::clan::ClanWarState::Mutual
    );
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::A_CLAN_WAR_WITH_S1_HAS_STARTED_THE_CLAN_THAT_WITHDRAWS_FROM_THE_WAR_FIRST_WILL_LOSE_10_000_CLAN_REPUTATION_ANY_CLAN_THAT_CANCELS_THE_WAR_WILL_BE_UNABLE_TO_DECLARE_A_WAR_FOR_1_WEEK_IF_YOUR_CLAN_MEMBER_IS_KILLED_BY_THE_OTHER_CLAN_XP_DECREASES_BY_1_4_OF_THE_AMOUNT_THAT_DECREASES_IN_THE_HUNTING_GROUND
    ));
    drain(&mut a_rx);

    world.clans.get_mut(&5000).unwrap().reputation_score = 10;
    world.clans.get_mut(&5001).unwrap().reputation_score = 20;
    world.player_mut(3001).level = 40;
    drain_db(&mut db_rx);
    clans::clan_war_on_kill(&mut world, 3003, 3001);
    assert_eq!(
        world.clans[&5000].reputation_score, 9,
        "victim clan loses 1"
    );
    assert_eq!(
        world.clans[&5001].reputation_score, 21,
        "killer clan gains 1"
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveClanWar { .. }))
    );

    world.clans.get_mut(&5000).unwrap().reputation_score = 0;
    clans::clan_war_on_kill(&mut world, 3003, 3001);
    assert_eq!(world.clans[&5000].reputation_score, 0);
    assert_eq!(world.clans[&5001].reputation_score, 21);
}

#[test]
fn a_war_blocks_dissolving_the_clan() {
    let (mut world, _db_rx, [mut a_rx, _b_rx]) = at_war(model::clan::ClanWarState::Mutual);
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_dissolve_clan"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::YOU_CANNOT_DISSOLVE_A_CLAN_WHILE_ENGAGED_IN_A_WAR
    ));
    assert_eq!(world.clans[&5000].dissolving_expiry_time, 0);
}

#[test]
fn a_cease_fire_is_paid_in_reputation() {
    let (mut world, mut db_rx, [mut a_rx, _b_rx]) = at_war(model::clan::ClanWarState::Mutual);
    clans::handle_request_stop_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(has_sm(
        &drain(&mut a_rx),
        server_packets::sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW
    ));
    world.clans.get_mut(&5000).unwrap().reputation_score = 10_500;
    clans::handle_request_stop_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(
        clans::war_between(&world, 5000, 5001).is_none(),
        "war deleted"
    );
    assert_eq!(
        world.clans[&5000].reputation_score, 500,
        "10,000 reputation paid"
    );
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::YOUR_CLAN_LOST_10_000_REPUTATION_POINTS_FOR_WITHDRAWING_FROM_THE_CLAN_WAR)
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteClanWar { .. }))
    );
}

#[test]
fn a_surrender_gives_the_other_side_the_win() {
    let (mut world, _db_rx, [mut a_rx, mut b_rx]) =
        at_war(model::clan::ClanWarState::BloodDeclaration);
    clans::handle_request_surrender_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::YOU_CANNOT_DECLARE_DEFEAT_AS_IT_HAS_NOT_BEEN_7_DAYS_SINCE_STARTING_A_CLAN_WAR_WITH_CLAN_S1)
    );
    world.clan_wars.last_mut().unwrap().state = model::clan::ClanWarState::Mutual;
    world.clans.get_mut(&5000).unwrap().reputation_score = 5_500;
    clans::handle_request_surrender_pledge_war(&mut world, 1, &name_body("Clan5001"));
    let war = clans::war_between(&world, 5000, 5001).expect("kept until the delete task");
    assert_eq!(war.winner_id, 5001);
    assert!(war.end_time > 0);
    assert_eq!(world.clans[&5000].reputation_score, 500);
    let a_pkts = drain(&mut a_rx);
    assert!(
        a_pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SURRENDER_PLEDGE_WAR)
    );
    assert!(has_sm(
        &a_pkts,
        server_packets::sm_ids::THE_WAR_ENDED_BY_YOUR_DEFEAT_DECLARATION_WITH_THE_S1_CLAN
    ));
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::THE_WAR_ENDED_BY_THE_S1_CLAN_S_DEFEAT_DECLARATION_YOU_HAVE_WON_THE_CLAN_WAR_OVER_THE_S1_CLAN)
    );
    // The WIN state blocks the winner from redeclaring, with the 21-day
    // message.
    world.clans.get_mut(&5001).unwrap().level = 5;
    world.clans.get_mut(&5000).unwrap().level = 5;
    pad_clan(&mut world, 5000, 15);
    pad_clan(&mut world, 5001, 15);
    clans::handle_request_start_pledge_war(&mut world, 2, &name_body("Clan5000"));
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::YOU_CAN_T_DECLARE_A_WAR_BECAUSE_THE_21_DAY_PERIOD_HASN_T_PASSED_AFTER_A_DEFEAT_DECLARATION_WITH_THE_S1_CLAN)
    );
    clans::delete_clan_wars(&mut world, 5000, 5001);
    assert!(clans::war_between(&world, 5000, 5001).is_none());
}

#[test]
fn an_unanswered_declaration_times_out_as_a_tie() {
    let (mut world, _db_rx, [mut a_rx, mut b_rx]) =
        at_war(model::clan::ClanWarState::BloodDeclaration);
    clans::handle_clan_war_timeout(&mut world, 5000, 5001);
    let war = clans::war_between(&world, 5000, 5001).unwrap();
    assert_eq!(war.state, model::clan::ClanWarState::Tie);
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::BECAUSE_CLAN_S1_DID_NOT_FIGHT_BACK_FOR_1_WEEK_THE_CLAN_WAR_WAS_CANCELLED)
    );
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::A_CLAN_WAR_DECLARED_BY_CLAN_S1_WAS_CANCELLED
    ));

    let (mut world, ..) = at_war(model::clan::ClanWarState::Mutual);
    clans::handle_clan_war_timeout(&mut world, 5000, 5001);
    let war = clans::war_between(&world, 5000, 5001).unwrap();
    assert_eq!(war.state, model::clan::ClanWarState::Mutual);
}

/// The progress bands of the kill difference are <= -50, <= -20, <= 19, <= 49
/// and above.
#[test]
fn a_war_reports_its_progress_band_and_seconds_left() {
    let mut war = model::clan::ClanWar::new(1, 2, model::clan::ClanWarState::Mutual, 0);
    for (attacker, attacked, side1, side2) in [
        (0, 0, 2, 2),
        (19, 0, 2, 2),
        (20, 0, 3, 1),
        (49, 0, 3, 1),
        (50, 0, 4, 0),
        (0, 70, 0, 4),
    ] {
        war.attacker_kills = attacker;
        war.attacked_kills = attacked;
        assert_eq!(
            (war.war_progress(1), war.war_progress(2)),
            (side1, side2),
            "{attacker}:{attacked}"
        );
    }
    assert_eq!(war.remaining_time(86_400_000), 6 * 86_400);
    assert_eq!(war.remaining_time(8 * 86_400_000), -86_400);
}

#[test]
fn the_war_tab_writes_progress_and_a_countdown() {
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    let mut war = model::clan::ClanWar::new(
        5000,
        5001,
        model::clan::ClanWarState::Mutual,
        commons::util::now_millis() - 86_400_000,
    );
    war.attacker_kills = 30;
    world.clan_wars.push(war);
    drain(&mut a_rx);

    let mut w = PacketWriter::new();
    w.write_i32(0); // page
    w.write_i32(0); // tab
    clans::handle_request_pledge_war_list(&world, 1, &w.into_bytes());
    let pkts = drain(&mut a_rx);
    let pkt = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_RECEIVE_WAR_LIST))
        .expect("PledgeReceiveWarList");
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32().unwrap(), 0, "tab");
    assert_eq!(r.read_i32().unwrap(), 1, "one war");
    assert_eq!(r.read_string().unwrap(), "Clan5001");
    assert_eq!(r.read_i32().unwrap(), 2, "MUTUAL");
    let remaining = r.read_i32().unwrap();
    assert!(
        (5 * 86_400..=6 * 86_400).contains(&remaining),
        "about six days left, got {remaining}"
    );
    assert_eq!(r.read_i32().unwrap(), 30, "score");
    assert_eq!(r.read_i32().unwrap(), 3, "HIGH");
    assert_eq!(r.read_i32().unwrap(), 0, "kills to start");
}
