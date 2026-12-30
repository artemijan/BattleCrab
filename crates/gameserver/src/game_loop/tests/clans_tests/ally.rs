//! Alliances: creating and joining one, leaving, dismissal, and the
//! penalties each carries.

use super::*;
use network::server_packets::sm_ids;

type Rx = UnboundedReceiver<bytes::Bytes>;

/// Two level-5 clans, 5000 of player 3001 and 5001 of player 3003, their
/// leaders in game as clients 1 and 2 by a village master.
fn two_clans() -> (World, db::CmdRx, Rx, Rx) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    for (clan, leader) in [(5000, 3001), (5001, 3003)] {
        install_clan(&mut world, clan, &[leader]);
        world.clans.get_mut(&clan).unwrap().level = 5;
    }
    drain_db(&mut db_rx);
    (world, db_rx, a_rx, b_rx)
}

/// Put a clan into the alliance clan 5000 leads, with no penalty.
fn put_in_alliance(world: &mut World, clan_id: i32) {
    let clan = world.clans.get_mut(&clan_id).unwrap();
    clan.ally_id = 5000;
    clan.ally_name = "GoldenPact".into();
    clan.ally_penalty_expiry_time = 0;
    clan.ally_penalty_type = 0;
    let leader = clan.leader_id;
    world.player_mut(leader).ally_id = 5000;
}

/// [`two_clans`], both in the alliance clan 5000 leads.
fn alliance() -> (World, Rx, Rx) {
    let (mut world, _db_rx, a_rx, b_rx) = two_clans();
    put_in_alliance(&mut world, 5000);
    put_in_alliance(&mut world, 5001);
    (world, a_rx, b_rx)
}

fn ask_master(world: &mut World, client: u32, command: &str) {
    bypass(world, client, &format!("npc_{NPC_OID}_{command}"));
}

/// Creating an alliance: the level and name guards, then the clan leads its
/// own alliance, whose name is taken.
#[test]
fn creating_an_alliance() {
    let (mut world, mut db_rx, mut a_rx, mut b_rx) = two_clans();

    world.clans.get_mut(&5000).unwrap().level = 4;
    ask_master(&mut world, 1, "create_ally GoldenPact");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::TO_CREATE_AN_ALLIANCE_YOUR_CLAN_MUST_BE_LEVEL_5_OR_HIGHER
    ));
    world.clans.get_mut(&5000).unwrap().level = 5;

    ask_master(&mut world, 1, "create_ally Bad Name");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::INCORRECT_ALLIANCE_NAME_PLEASE_TRY_AGAIN
    ));
    assert_eq!(world.clans[&5000].ally_id, 0, "refused both times");

    ask_master(&mut world, 1, "create_ally GoldenPact");
    let clan = &world.clans[&5000];
    assert_eq!(
        (clan.ally_id, clan.ally_name.as_str()),
        (5000, "GoldenPact")
    );
    assert_eq!(world.player(3001).ally_id, 5000, "leader's ally id synced");
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanAlly {
            clan_id: 5000,
            ally_id: 5000,
            ..
        }
    )));

    // A second clan cannot reuse the ally name.
    ask_master(&mut world, 2, "create_ally GoldenPact");
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::THAT_ALLIANCE_NAME_ALREADY_EXISTS
    ));
}

/// The invite: refused at war, declined with both sides told, accepted for the
/// whole clan (members' ally id synced), and refused past the 3-clan cap.
#[test]
fn joining_an_alliance() {
    let (mut world, _db_rx, mut a_rx, mut b_rx) = two_clans();
    put_in_alliance(&mut world, 5000);

    world.clan_wars.push(model::clan::ClanWar::new(
        5000,
        5001,
        model::clan::ClanWarState::Mutual,
        1,
    ));
    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_MAY_NOT_ALLY_WITH_A_CLAN_YOU_ARE_CURRENTLY_AT_WAR_WITH_THAT_WOULD_BE_DIABOLICAL_AND_TREACHEROUS
    ));
    world.clan_wars.clear();

    // Invite → dialog; decline → both notified.
    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    let b_pkts = drain(&mut b_rx);
    assert!(has_opcode(
        &b_pkts,
        server_packets::opcodes::ASK_JOIN_ALLIANCE
    ));
    assert!(has_sm(
        &b_pkts,
        sm_ids::S1_LEADER_S2_HAS_REQUESTED_AN_ALLIANCE
    ));
    clans::handle_request_answer_join_ally(&mut world, 2, &int_body(0));
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::NO_RESPONSE_YOUR_ENTRANCE_TO_THE_ALLIANCE_HAS_BEEN_CANCELLED
    ));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::NO_RESPONSE_INVITATION_TO_JOIN_AN_ALLIANCE_HAS_BEEN_CANCELLED
    ));
    assert_eq!(world.clans[&5001].ally_id, 0, "declined");

    // Accept: the whole clan joins.
    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    drain(&mut b_rx);
    clans::handle_request_answer_join_ally(&mut world, 2, &int_body(1));
    assert_eq!(world.clans[&5001].ally_id, 5000);
    assert_eq!(world.clans[&5001].ally_name, "GoldenPact");
    assert_eq!(world.player(3003).ally_id, 5000);
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::YOU_HAVE_ACCEPTED_THE_ALLIANCE
    ));

    // The 3-clan cap: a third member clan fills the alliance.
    install_clan(&mut world, 5002, &[3005]);
    world.clans.get_mut(&5002).unwrap().ally_id = 5000;
    let _c_rx = ingame_player(&mut world, 3, 3007, 0, 0, 0);
    install_clan(&mut world, 5003, &[3007]);
    drain(&mut a_rx);
    clans::handle_request_join_ally(&mut world, 1, &int_body(3007));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_HAVE_EXCEEDED_THE_LIMIT
    ));
}

/// Allied clans: the ally window opens for a member, neither may declare war
/// on the other, and neither may dissolve.
#[test]
fn allied_clans_cannot_fight_or_dissolve() {
    let (mut world, mut a_rx, mut b_rx) = alliance();

    clans::handle_request_ally_info(&world, 2);
    let b_pkts = drain(&mut b_rx);
    assert!(has_opcode(&b_pkts, server_packets::opcodes::ALLIANCE_INFO));
    assert!(has_sm(&b_pkts, sm_ids::ALLIANCE_INFORMATION));

    pad_clan(&mut world, 5000, 15);
    pad_clan(&mut world, 5001, 15);
    clans::handle_request_start_pledge_war(&mut world, 1, &name_body("Clan5001"));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::A_DECLARATION_OF_CLAN_WAR_AGAINST_AN_ALLIED_CLAN_CAN_T_BE_MADE
    ));
    ask_master(&mut world, 1, "dissolve_clan");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_OPPOSING_CLAN_HAS_REQUESTED_TO_DISSOLVE
    ));
}

/// The alliance leader cannot leave; a member clan can, and its penalty
/// (type 1) keeps it from joining again.
#[test]
fn leaving_an_alliance_blocks_rejoining() {
    let (mut world, mut a_rx, mut b_rx) = alliance();

    clans::handle_ally_leave(&mut world, 1);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::ALLIANCE_LEADERS_CANNOT_WITHDRAW
    ));

    clans::handle_ally_leave(&mut world, 2);
    let b = &world.clans[&5001];
    assert_eq!(b.ally_id, 0);
    assert_eq!(
        b.ally_penalty_type,
        model::clan::ALLY_PENALTY_TYPE_CLAN_LEAVED
    );
    assert!(b.ally_penalty_expiry_time > 0);
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::YOU_HAVE_WITHDRAWN_FROM_THE_ALLIANCE
    ));

    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::S1_CLAN_CANNOT_JOIN_THE_ALLIANCE_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_ALLIANCE
    ));
}

/// Dismissing a clan stamps penalty 2 on it and 3 on the leader's clan, which
/// then may invite nobody.
#[test]
fn dismissing_a_clan_blocks_inviting() {
    let (mut world, mut a_rx, _b_rx) = alliance();

    clans::handle_ally_dismiss(&mut world, 1, &name_body("Clan5001"));
    assert_eq!(world.clans[&5001].ally_id, 0);
    assert_eq!(
        world.clans[&5001].ally_penalty_type,
        model::clan::ALLY_PENALTY_TYPE_CLAN_DISMISSED
    );
    assert_eq!(
        world.clans[&5000].ally_penalty_type,
        model::clan::ALLY_PENALTY_TYPE_DISMISS_CLAN
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_HAVE_SUCCEEDED_IN_EXPELLING_THE_CLAN
    ));

    // The dismissed clan's own penalty lifted, the leader's still refuses.
    let b = world.clans.get_mut(&5001).unwrap();
    b.ally_penalty_expiry_time = 0;
    b.ally_penalty_type = 0;
    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_MAY_NOT_ACCEPT_ANY_CLAN_WITHIN_A_DAY_AFTER_EXPELLING_ANOTHER_CLAN
    ));
}

/// Dissolution puts everyone out and tells them; penalty 4 keeps the
/// ex-leader's clan from creating another.
#[test]
fn dissolving_an_alliance_blocks_creating_another() {
    let (mut world, mut a_rx, mut b_rx) = alliance();

    clans::handle_request_dismiss_ally(&mut world, 1);
    assert_eq!(world.clans[&5000].ally_id, 0);
    assert_eq!(world.clans[&5001].ally_id, 0);
    assert_eq!(
        world.clans[&5000].ally_penalty_type,
        model::clan::ALLY_PENALTY_TYPE_DISSOLVE_ALLY
    );
    for rx in [&mut a_rx, &mut b_rx] {
        assert!(has_sm(&drain(rx), sm_ids::THE_ALLIANCE_HAS_BEEN_DISSOLVED));
    }
    ask_master(&mut world, 1, "create_ally NewPact");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_CREATE_A_NEW_ALLIANCE_WITHIN_1_DAY_OF_DISSOLUTION
    ));
}
