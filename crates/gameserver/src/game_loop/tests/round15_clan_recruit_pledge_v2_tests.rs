//! Round 15, network batch 8: the clan recruitment board and the pledge V2
//! window. The applicant list and the draft-list search read an online
//! player's name, level and class live; the draft search clamps its level
//! bounds; accepting an application asks for the invite privilege and the
//! clan-side join checks; an open-joining sign-in needs an open listing; a
//! dissolved clan leaves the board.

use super::clans_tests::{install_clan, pad_clan};
use super::*;

use crate::game_loop::clans;
use commons::network::PacketReader;

fn apply_body(karma: i32, clan_id: i32, message: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(karma);
    w.write_i32(clan_id);
    w.write_string(message);
    w.into_bytes()
}

fn accept_body(accept: i32, player_id: i32, clan_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(accept);
    w.write_i32(player_id);
    w.write_i32(clan_id);
    w.into_bytes()
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

fn listing(clan_id: i32, application_type: i32) -> model::clan_entry::PledgeRecruitInfo {
    model::clan_entry::PledgeRecruitInfo {
        clan_id,
        karma: 0,
        information: "info".into(),
        detailed_information: "detail".into(),
        application_type,
        recruit_type: 0,
    }
}

/// `ExPledgeWaitingList` writes the applicant's class and level as
/// `PledgeApplicantInfo`'s getters read them: from the player while online.
/// The port wrote class 0 and the level at apply time.
#[test]
fn waiting_list_reads_an_online_applicants_class_and_level() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    clans::handle_request_pledge_waiting_apply(&mut world, 2, &apply_body(0, 5000, "hi"));
    drain(&mut b_rx);
    drain(&mut a_rx);
    {
        let p = world.objects.get_component_mut::<Player>(&3003).unwrap();
        p.class_id = 88;
        p.level = 77;
        p.name = "Renamed".into();
    }

    clans::handle_request_pledge_waiting_list(&world, 1, &5000i32.to_le_bytes());
    let list = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0144))
        .expect("ExPledgeWaitingList");
    let mut r = PacketReader::new(&list[3..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(3003));
    assert_eq!(r.read_string().as_deref(), Some("Renamed"));
    assert_eq!(r.read_i32(), Some(88), "class id");
    assert_eq!(r.read_i32(), Some(77), "level");
}

/// `RequestPledgeDraftListSearch` clamps both level bounds to 0..=107 and
/// filters on the waiting player's live level.
#[test]
fn draft_search_clamps_bounds_and_reads_the_live_level() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    world.recruit_waiting.insert(
        3003,
        model::clan_entry::PledgeWaitingInfo {
            player_id: 3003,
            level: 20,
            karma: 0,
            class_id: 0,
            name: "P3003".into(),
        },
    );
    {
        let p = world.objects.get_component_mut::<Player>(&3003).unwrap();
        p.level = 90;
        p.class_id = 93;
    }
    let search = |min: i32, max: i32| {
        let mut w = PacketWriter::new();
        w.write_i32(min);
        w.write_i32(max);
        w.write_i32(0);
        w.write_string("");
        w.write_i32(3);
        w.write_i32(1);
        w.into_bytes()
    };
    // A max of 999 is read as 107; level 90 (not the stored 20) matches.
    clans::handle_request_pledge_draft_list_search(&world, 1, &search(50, 999));
    let found = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0146))
        .expect("ExPledgeDraftListSearch");
    let mut r = PacketReader::new(&found[3..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(3003));
    assert_eq!(r.read_string().as_deref(), Some("P3003"));
    assert_eq!(r.read_i32(), Some(0), "karma");
    assert_eq!(r.read_i32(), Some(93), "class id");
    assert_eq!(r.read_i32(), Some(90), "level");

    // A negative min is read as 0, and a max below the level excludes him.
    clans::handle_request_pledge_draft_list_search(&world, 1, &search(-5, 30));
    let found = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0146))
        .expect("ExPledgeDraftListSearch");
    assert_eq!(PacketReader::new(&found[3..]).read_i32(), Some(0));
}

/// J, fixed: Java lets any member accept or reject an application. The port
/// asks for the invite privilege; the application stays.
#[test]
fn accepting_an_application_needs_the_invite_privilege() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut m_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    clans::handle_request_pledge_waiting_apply(&mut world, 3, &apply_body(0, 5000, "hi"));
    drain(&mut b_rx);
    drain(&mut m_rx);

    for accept in [1, 0] {
        clans::handle_request_pledge_waiting_user_accept(
            &mut world,
            2,
            &accept_body(accept, 3003, 5000),
        );
        assert!(
            sm_ids_of(&drain(&mut m_rx))
                .contains(&server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT)
        );
    }
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        0
    );
    assert!(
        world
            .recruit_applicants
            .get(&5000)
            .is_some_and(|m| m.contains_key(&3003)),
        "application kept"
    );

    // With the privilege, the member may accept.
    world
        .objects
        .get_component_mut::<Player>(&3002)
        .unwrap()
        .clan_privs = model::clan::CL_JOIN_CLAN;
    clans::handle_request_pledge_waiting_user_accept(&mut world, 2, &accept_body(1, 3003, 5000));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        5000
    );
}

/// J, fixed: accepting runs the clan-side checks the open-joining sign-in
/// makes: the day-long penalty after a dismissal, and the member cap.
#[test]
fn accepting_an_application_checks_penalty_and_member_cap() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    clans::handle_request_pledge_waiting_apply(&mut world, 2, &apply_body(0, 5000, "hi"));
    drain(&mut b_rx);
    drain(&mut a_rx);

    world.clans.get_mut(&5000).unwrap().char_penalty_expiry_time =
        commons::util::now_millis() + 3_600_000;
    clans::handle_request_pledge_waiting_user_accept(&mut world, 1, &accept_body(1, 3003, 5000));
    assert!(sm_ids_of(&drain(&mut a_rx)).contains(
        &server_packets::sm_ids::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER
    ));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        0
    );

    world.clans.get_mut(&5000).unwrap().char_penalty_expiry_time = 0;
    let cap = world.data.clan_levels.member_limit(1, 0);
    pad_clan(&mut world, 5000, cap);
    clans::handle_request_pledge_waiting_user_accept(&mut world, 1, &accept_body(1, 3003, 5000));
    assert!(sm_ids_of(&drain(&mut a_rx)).contains(
        &server_packets::sm_ids::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME
    ));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        0
    );
    assert!(
        world
            .recruit_applicants
            .get(&5000)
            .is_some_and(|m| m.contains_key(&3003)),
        "application kept"
    );
}

/// J, fixed: an open-joining sign-in is refused on a listing that wants
/// the leader's approval (`application_type` 0).
#[test]
fn open_joining_needs_an_open_listing() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.recruit_clans.insert(5000, listing(5000, 0));
    drain(&mut b_rx);

    clans::handle_request_pledge_sign_in_for_open_joining_method(
        &mut world,
        2,
        &5000i32.to_le_bytes(),
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        0
    );
    assert!(drain(&mut b_rx).is_empty());

    world.recruit_clans.insert(5000, listing(5000, 1));
    clans::handle_request_pledge_sign_in_for_open_joining_method(
        &mut world,
        2,
        &5000i32.to_le_bytes(),
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id,
        5000
    );
}

/// `ClanTable.destroyClan` → `ClanEntryManager.removeFromClanList`: a
/// dissolved clan's listing leaves the board and its row is deleted.
#[test]
fn a_dissolved_clan_leaves_the_recruitment_board() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.recruit_clans.insert(5000, listing(5000, 1));
    drain_db(&mut db_rx);

    clans::destroy_clan(&mut world, 5000);
    assert!(!world.recruit_clans.contains_key(&5000));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 5000 }))
    );
}

/// J, fixed: Java's accept joins whichever clanless player the packet names.
/// Only an application the player sent to this clan, still pending, will do.
#[test]
fn accepting_needs_the_players_own_pending_application() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _o_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3002]);
    let accept = |world: &mut World| {
        clans::handle_request_pledge_waiting_user_accept(world, 1, &accept_body(1, 3003, 5000));
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .clan_id
    };

    assert_eq!(accept(&mut world), 0, "never applied");
    clans::handle_request_pledge_waiting_apply(&mut world, 3, &apply_body(0, 5001, "hi"));
    assert_eq!(accept(&mut world), 0, "applied to another clan");
    clans::handle_request_pledge_waiting_apply(&mut world, 3, &apply_body(0, 5000, "hi"));
    assert_eq!(accept(&mut world), 5000, "applied here");
    // Joining withdraws the other application, or that clan could take the
    // player on it once they leave this one.
    assert!(world.recruit_applicants.values().all(|m| m.is_empty()));
}
