//! Recruitment: the board, applicants, rejections, the draft list, and
//! open-joining sign-in.

use super::*;

/// The clan-entry queries the clan window fires on open (ex 0xD3/0xDE):
/// `ExPledgeRecruitInfo` echoes the clan summary with an empty sub-pledge
/// list, `ExPledgeRecruitApplyInfo` always answers DEFAULT until the G18
/// `ClanEntryManager` lands, and an unknown clan id stays silent.
#[test]
fn clan_entry_queries() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    let clan_id = 0x7000_0002;
    world.clans.insert(
        clan_id,
        Clan {
            name: "Recruiters".into(),
            level: 3,
            members: vec![clan_member_p(3001), clan_member_p(3002)],
            ..test_clan(clan_id, 3001)
        },
    );

    // ExPledgeRecruitApplyInfo: status DEFAULT (0) — nothing is registered.
    clans::handle_request_pledge_recruit_apply_info(&world, 1);
    let pkts = drain(&mut rx);
    let apply = pkts
        .iter()
        .find(|p| is_ex(p, 0x0140))
        .expect("ExPledgeRecruitApplyInfo");
    assert_eq!(&apply[3..7], &0i32.to_le_bytes());

    // ExPledgeRecruitInfo: name, leader name, level, member count, 0 sub-pledges.
    clans::handle_request_pledge_recruit_info(&world, 1, &clan_id.to_le_bytes());
    let pkts = drain(&mut rx);
    let info = pkts
        .iter()
        .find(|p| is_ex(p, 0x013f))
        .expect("ExPledgeRecruitInfo");
    let mut r = commons::network::PacketReader::new(&info[3..]);
    assert_eq!(r.read_string().unwrap(), "Recruiters");
    assert_eq!(r.read_string().unwrap(), "P3001");
    assert_eq!(r.read_i32().unwrap(), 3); // clan level
    assert_eq!(r.read_i32().unwrap(), 2); // member count
    assert_eq!(r.read_i32().unwrap(), 0); // sub-pledge count

    // Unknown clan id: Java's ClanTable miss returns without an answer.
    clans::handle_request_pledge_recruit_info(&world, 1, &0x7999_9999i32.to_le_bytes());
    assert!(drain(&mut rx).is_empty());
}

// --- G18 slice 1: membership lifecycle ---

fn draft_list_apply_body(apply_type: i32, karma: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(apply_type);
    w.write_i32(karma);
    w.into_bytes()
}

fn board_access_body(
    apply_type: i32,
    karma: i32,
    info: &str,
    detail: &str,
    app_type: i32,
    recruit_type: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(apply_type);
    w.write_i32(karma);
    w.write_string(info);
    w.write_string(detail);
    w.write_i32(app_type);
    w.write_i32(recruit_type);
    w.into_bytes()
}

fn waiting_apply_body(karma: i32, clan_id: i32, message: &str) -> Vec<u8> {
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

/// The clan window's default "show all" search, at `page`.
fn board_search_body(page: i32) -> Vec<u8> {
    board_query_body(0, "", page)
}

fn board_query_body(search_type: i32, query: &str, page: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(-1); // clan level
    w.write_i32(-1); // karma
    w.write_i32(search_type);
    w.write_string(query);
    w.write_i32(0); // sort
    w.write_i32(1); // descending
    w.write_i32(page);
    w.write_i32(0); // application type
    w.into_bytes()
}

/// A clan leader registers/updates/removes the clan on the recruitment
/// board: privilege gate, the re-registration lock after cancelling, and a
/// search that answers one `ExPledgeRecruitBoardSearch` page, empty at first,
/// and then finds the listing.
#[test]
fn recruit_board_register_update_remove_and_search() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003]);
    world.clans.get_mut(&5000).unwrap().level = 4;
    drain_db(&mut db_rx);

    // Nothing listed: 0 total pages, 0 clans, the requested page echoed.
    drain(&mut a_rx);
    let search = board_search_body(3);
    clans::handle_request_pledge_recruit_board_search(&world, 1, &search);
    let pkts = drain(&mut a_rx);
    let page = pkts
        .iter()
        .find(|p| is_ex(p, 0x0141))
        .expect("ExPledgeRecruitBoardSearch");
    let mut r = commons::network::PacketReader::new(&page[3..]);
    assert_eq!(r.read_i32().unwrap(), 3); // current page echoed
    assert_eq!(r.read_i32().unwrap(), 0); // total pages
    assert_eq!(r.read_i32().unwrap(), 0); // clans on this page

    // Truncated packet (missing the page int): dropped silently.
    let short = &search[..search.len() - 8];
    clans::handle_request_pledge_recruit_board_search(&world, 1, short);
    assert!(drain(&mut a_rx).is_empty());

    // A plain member without CL_MANAGE_RANKS cannot register the clan.
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        2,
        &board_access_body(1, 0, "Hi", "Details", 0, 0),
    );
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::ONLY_THE_CLAN_LEADER_OR_SOMEONE_WITH_RANK_MANAGEMENT_AUTHORITY_MAY_REGISTER_THE_CLAN)
    );

    // The leader registers.
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(1, 3, "LookingForMembers", "Come raid with us", 1, 0),
    );
    assert!(world.recruit_clans.contains_key(&5000));
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::ENTRY_APPLICATION_COMPLETE_USE_MY_APPLICATION_TO_CHECK_OR_CANCEL_YOUR_APPLICATION_APPLICATION_IS_AUTOMATICALLY_CANCELLED_AFTER_30_DAYS_IF_YOU_CANCEL_APPLICATION_YOU_CANNOT_APPLY_AGAIN_FOR_5_MIN)
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::InsertPledgeRecruit { clan_id: 5000, .. }))
    );

    // A search with no filters finds it.
    clans::handle_request_pledge_recruit_board_search(&world, 1, &board_search_body(1));
    let pkts = drain(&mut a_rx);
    let page = pkts
        .iter()
        .find(|p| is_ex(p, 0x0141))
        .expect("board search");
    let mut r = commons::network::PacketReader::new(&page[3..]);
    assert_eq!(r.read_i32().unwrap(), 1); // page
    assert_eq!(r.read_i32().unwrap(), 1); // total pages
    assert_eq!(r.read_i32().unwrap(), 1); // 1 clan on the page
    assert_eq!(r.read_i32().unwrap(), 5000); // clan id

    // By the clan's name (type 1) or its leader's.
    world.clans.get_mut(&5000).unwrap().name = "Crabs".into();
    let leader = world.clans[&5000].leader_name().to_string();
    assert!(!leader.is_empty() && !leader.contains("rab"));
    for (search_type, query, found) in [
        (1, "crab", 1),
        (1, leader.as_str(), 0),
        (0, leader.as_str(), 1),
        (0, "crab", 0),
    ] {
        let body = board_query_body(search_type, query, 1);
        clans::handle_request_pledge_recruit_board_search(&world, 1, &body);
        let page = drain(&mut a_rx);
        let page = page.iter().find(|p| is_ex(p, 0x0141)).unwrap();
        // Past the opcodes, the page and the total of pages.
        let count = i32::from_le_bytes(page[11..15].try_into().unwrap());
        assert_eq!(count, found, "type {search_type}: {query}");
    }

    // The detail pane.
    clans::handle_request_pledge_recruit_board_detail(&world, 1, &int_body(5000));
    let pkts = drain(&mut a_rx);
    let detail = pkts
        .iter()
        .find(|p| is_ex(p, 0x0142))
        .expect("board detail");
    let mut r = commons::network::PacketReader::new(&detail[3..]);
    assert_eq!(r.read_i32().unwrap(), 5000);
    assert_eq!(r.read_i32().unwrap(), 3);
    assert_eq!(r.read_string().unwrap(), "LookingForMembers");

    // A listed clan cannot register a second time, only update its row.
    let row = |world: &World| {
        let r = &world.recruit_clans[&5000];
        (
            r.karma,
            r.information.clone(),
            r.detailed_information.clone(),
        )
    };
    let before = row(&world);
    drain_db(&mut db_rx);
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(1, 4, "Second", "Registration", 1, 0),
    );
    assert_eq!(row(&world), before, "the second registration is refused");
    assert!(drain_db(&mut db_rx).is_empty());
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(2, 5, "Updated", "New details", 1, 0),
    );
    assert_eq!(
        row(&world),
        (5, "Updated".to_string(), "New details".to_string())
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdatePledgeRecruit { clan_id: 5000, karma: 5, information, .. }
            if information == "Updated"
    )));

    // ApplyInfo now answers ORDERED for the leader.
    clans::handle_request_pledge_recruit_apply_info(&world, 1);
    let apply = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0140))
        .expect("ExPledgeRecruitApplyInfo");
    assert_eq!(&apply[3..7], &1i32.to_le_bytes(), "ORDERED");

    // Remove, then re-register is locked for 5 minutes.
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(0, 0, "", "", 0, 0),
    );
    assert!(!world.recruit_clans.contains_key(&5000));
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(1, 3, "Again", "Details", 1, 0),
    );
    assert!(!world.recruit_clans.contains_key(&5000), "locked out");
    assert!(
        has_sm(&drain(&mut a_rx), server_packets::sm_ids::YOU_MAY_APPLY_FOR_ENTRY_AFTER_S1_MIN_DUE_TO_CANCELLING_YOUR_APPLICATION)
    );
}

/// A clanless player applies to a specific clan; the leader gets the alarm,
/// views the queue, and accepts — reusing the shared join path.
#[test]
fn recruit_applicant_apply_and_accept() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0); // clan leader
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0); // clanless applicant
    install_clan(&mut world, 5000, &[3001]);
    drain_db(&mut db_rx);
    drain(&mut a_rx);

    clans::handle_request_pledge_waiting_apply(
        &mut world,
        2,
        &waiting_apply_body(0, 5000, "Let me in!"),
    );
    assert!(
        world
            .recruit_applicants
            .get(&5000)
            .is_some_and(|m| m.contains_key(&3003))
    );
    let b_pkts = drain(&mut b_rx);
    assert!(
        b_pkts.iter().any(|p| is_ex(p, 0x0140)),
        "WAITING status ack"
    );
    assert!(
        drain(&mut a_rx).iter().any(|p| is_ex(p, 0x0147)),
        "leader gets the alarm"
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpsertPledgeApplicant {
            player_id: 3003,
            clan_id: 5000,
            ..
        }
    )));

    // The applicant checks their own status.
    clans::handle_request_pledge_waiting_applied(&world, 2);
    let applied = drain(&mut b_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0143))
        .expect("applied");
    let mut r = commons::network::PacketReader::new(&applied[3..]);
    assert_eq!(r.read_i32().unwrap(), 5000);

    // The leader views the queue.
    clans::handle_request_pledge_waiting_list(&world, 1, &int_body(5000));
    let list = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0144))
        .expect("waiting list");
    let mut r = commons::network::PacketReader::new(&list[3..]);
    assert_eq!(r.read_i32().unwrap(), 1);
    assert_eq!(r.read_i32().unwrap(), 3003);

    // Accept: the applicant joins through the shared path, and the queue empties.
    clans::handle_request_pledge_waiting_user_accept(&mut world, 1, &accept_body(1, 3003, 5000));
    assert_eq!(world.player(3003).clan_id, 5000);
    assert!(
        !world
            .recruit_applicants
            .get(&5000)
            .is_some_and(|m| m.contains_key(&3003))
    );
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::ENTERED_THE_CLAN
    ));
}

/// Rejecting an applicant just drops the row.
#[test]
fn a_rejected_applicant_leaves_the_queue_and_does_not_join() {
    let (mut world, ..) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);

    clans::handle_request_pledge_waiting_apply(
        &mut world,
        2,
        &waiting_apply_body(0, 5000, "Pick me"),
    );
    clans::handle_request_pledge_waiting_user_accept(&mut world, 1, &accept_body(0, 3003, 5000));
    assert!(
        !world
            .recruit_applicants
            .get(&5000)
            .is_some_and(|m| m.contains_key(&3003))
    );
    assert_eq!(world.player(3003).clan_id, 0, "rejected, not joined");
}

/// The draft list (global "looking for clan" registry): add, search, remove,
/// and the 5-minute re-registration lock.
#[test]
fn draft_list_lifecycle() {
    let (mut world, ..) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);

    clans::handle_request_pledge_draft_list_apply(&mut world, 2, &draft_list_apply_body(1, 0));
    assert!(world.recruit_waiting.contains_key(&3003));
    assert!(
        has_sm(&drain(&mut b_rx), server_packets::sm_ids::ENTERED_INTO_WAITING_LIST_NAME_IS_AUTOMATICALLY_DELETED_AFTER_30_DAYS_IF_DELETE_FROM_WAITING_LIST_IS_USED_YOU_CANNOT_ENTER_NAMES_INTO_THE_WAITING_LIST_FOR_5_MIN)
    );

    let mut search = Vec::new();
    search.extend(0i32.to_le_bytes());
    search.extend(107i32.to_le_bytes());
    search.extend(0i32.to_le_bytes());
    search.extend(0u16.to_le_bytes());
    search.extend(0i32.to_le_bytes());
    search.extend(1i32.to_le_bytes());
    clans::handle_request_pledge_draft_list_search(&world, 1, &search);
    let found = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0146))
        .expect("draft search");
    let mut r = commons::network::PacketReader::new(&found[3..]);
    assert_eq!(r.read_i32().unwrap(), 1);
    assert_eq!(r.read_i32().unwrap(), 3003);

    clans::handle_request_pledge_draft_list_apply(&mut world, 2, &draft_list_apply_body(0, 0));
    assert!(!world.recruit_waiting.contains_key(&3003));
    assert!(has_sm(
        &drain(&mut b_rx),
        server_packets::sm_ids::ENTRY_APPLICATION_CANCELLED_YOU_MAY_APPLY_TO_A_NEW_CLAN_AFTER_5_MIN
    ));
    clans::handle_request_pledge_draft_list_apply(&mut world, 2, &draft_list_apply_body(1, 0));
    assert!(
        !world.recruit_waiting.contains_key(&3003),
        "locked out for 5 minutes"
    );
}

/// Open-joining sign-in: instant self-join on an open listing, gated on the
/// usual clan-full/penalty checks. J, fixed: a listing that wants the leader's
/// approval (`application_type` 0) takes nobody this way.
#[test]
fn open_joining_sign_in() {
    use server_packets::sm_ids as sm;
    type SetUp = fn(&mut World);
    let nothing: SetUp = |_| {};
    let cases: [(&str, i32, SetUp, Option<i16>); 4] = [
        ("the leader approves", 0, nothing, None),
        (
            "the clan's penalty after an oust",
            1,
            |world| world.clans.get_mut(&5000).unwrap().char_penalty_expiry_time = i64::MAX,
            Some(sm::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER),
        ),
        (
            "the player's rejoin penalty",
            1,
            |world| world.player_mut(3003).clan_join_expiry_time = i64::MAX,
            Some(sm::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN),
        ),
        (
            "a full clan: 15 in the main pledge at level 1",
            1,
            |world| pad_clan(world, 5000, 15),
            Some(sm::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME),
        ),
    ];
    let listed = |application_type: i32| {
        let (mut world, ..) = quest_test_world();
        let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
        install_clan(&mut world, 5000, &[3001]);
        clans::handle_request_pledge_recruit_board_access(
            &mut world,
            1,
            &board_access_body(1, 0, "Open", "Join us", application_type, 0),
        );
        assert!(world.recruit_clans.contains_key(&5000));
        drain(&mut b_rx);
        (world, b_rx)
    };
    for (label, application_type, set_up, expected) in cases {
        let (mut world, mut b_rx) = listed(application_type);
        set_up(&mut world);
        clans::handle_request_pledge_sign_in_for_open_joining_method(
            &mut world,
            2,
            &int_body(5000),
        );
        assert_eq!(world.player(3003).clan_id, 0, "{label}");
        let pkts = drain(&mut b_rx);
        assert_eq!(pkts.len(), expected.iter().len(), "{label}");
        assert!(expected.is_none_or(|sm| has_sm(&pkts, sm)), "{label}");
    }

    let (mut world, mut b_rx) = listed(1);
    clans::handle_request_pledge_sign_in_for_open_joining_method(&mut world, 2, &int_body(5000));
    assert_eq!(world.player(3003).clan_id, 5000);
    assert!(has_sm(&drain(&mut b_rx), sm::ENTERED_THE_CLAN));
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
    clans::handle_request_pledge_waiting_apply(&mut world, 2, &waiting_apply_body(0, 5000, "hi"));
    drain(&mut b_rx);
    drain(&mut a_rx);
    {
        let p = world.player_mut(3003);
        p.class_id = 88;
        p.level = 77;
        p.name = "Renamed".into();
    }

    clans::handle_request_pledge_waiting_list(&world, 1, &int_body(5000));
    let list = drain(&mut a_rx)
        .into_iter()
        .find(|p| is_ex(p, 0x0144))
        .expect("ExPledgeWaitingList");
    let mut r = commons::network::PacketReader::new(&list[3..]);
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
        let p = world.player_mut(3003);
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
    let mut r = commons::network::PacketReader::new(&found[3..]);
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
    assert_eq!(
        commons::network::PacketReader::new(&found[3..]).read_i32(),
        Some(0)
    );
}

/// `ClanTable.destroyClan` → `ClanEntryManager.removeFromClanList`: a
/// dissolved clan's listing leaves the board and its row is deleted.
#[test]
fn a_dissolved_clan_leaves_the_recruitment_board() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    clans::handle_request_pledge_recruit_board_access(
        &mut world,
        1,
        &board_access_body(1, 0, "Open", "Join us", 1, 0),
    );
    assert!(world.recruit_clans.contains_key(&5000));
    drain_db(&mut db_rx);

    clans::destroy_clan(&mut world, 5000);
    assert!(!world.recruit_clans.contains_key(&5000));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 5000 }))
    );
}

/// Who may accept an application, and which. J, fixed: Java lets any member
/// accept or reject, joins whichever clanless player the packet names, and
/// skips the clan-side checks of the open-joining sign-in.
#[test]
fn a_refused_accept_keeps_the_application() {
    use server_packets::sm_ids as sm;
    type SetUp = fn(&mut World);
    let nothing: SetUp = |_| {};
    // The clan applied to (0: none), the client that answers, its answer.
    type Case = (&'static str, i32, u32, i32, SetUp, Option<i16>);
    let cases: [Case; 7] = [
        (
            "accept without the invite privilege",
            5000,
            2,
            1,
            nothing,
            Some(sm::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT),
        ),
        (
            "reject without the invite privilege",
            5000,
            2,
            0,
            nothing,
            Some(sm::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT),
        ),
        ("never applied", 0, 1, 1, nothing, None),
        ("applied to another clan", 5001, 1, 1, nothing, None),
        (
            "the applicant's rejoin penalty",
            5000,
            1,
            1,
            |world| world.player_mut(3003).clan_join_expiry_time = i64::MAX,
            Some(sm::C1_CANNOT_JOIN_THE_CLAN_BECAUSE_ONE_DAY_HAS_NOT_YET_PASSED_SINCE_THEY_LEFT_ANOTHER_CLAN),
        ),
        (
            "the clan's day-long penalty after a dismissal",
            5000,
            1,
            1,
            |world| world.clans.get_mut(&5000).unwrap().char_penalty_expiry_time = i64::MAX,
            Some(sm::AFTER_A_CLAN_MEMBER_IS_DISMISSED_FROM_A_CLAN_THE_CLAN_MUST_WAIT_AT_LEAST_A_DAY_BEFORE_ACCEPTING_A_NEW_MEMBER),
        ),
        (
            "the member cap",
            5000,
            1,
            1,
            |world| pad_clan(world, 5000, 15),
            Some(sm::S1_IS_FULL_AND_CANNOT_ACCEPT_ADDITIONAL_CLAN_MEMBERS_AT_THIS_TIME),
        ),
    ];
    for (label, applied_to, client, accept, set_up, expected) in cases {
        let (mut world, mut rxs) = applicant_world();
        if applied_to != 0 {
            apply_to(&mut world, applied_to);
        }
        set_up(&mut world);
        for rx in &mut rxs {
            drain(rx);
        }
        clans::handle_request_pledge_waiting_user_accept(
            &mut world,
            client,
            &accept_body(accept, 3003, 5000),
        );
        assert_eq!(world.player(3003).clan_id, 0, "{label}");
        let sent = drain(&mut rxs[client as usize - 1]);
        assert_eq!(
            ids_after_opcode(&sent, server_packets::opcodes::SYSTEM_MESSAGE),
            Vec::from_iter(expected),
            "{label}"
        );
        if applied_to != 0 {
            let kept = world.recruit_applicants[&applied_to].contains_key(&3003);
            assert!(kept, "{label}: application kept");
        }
    }
}

/// A plain member with the invite privilege may accept. Joining withdraws the
/// player's other application, or that clan could take them on it once they
/// leave this one.
#[test]
fn an_accepted_applicant_has_no_other_application_left() {
    let (mut world, _rxs) = applicant_world();
    apply_to(&mut world, 5001);
    apply_to(&mut world, 5000);
    world.player_mut(3002).clan_privs = model::clan::CL_JOIN_CLAN;
    clans::handle_request_pledge_waiting_user_accept(&mut world, 2, &accept_body(1, 3003, 5000));
    assert_eq!(world.player(3003).clan_id, 5000);
    assert!(world.recruit_applicants.values().all(|m| m.is_empty()));
}

/// Clan 5000 of 3001 (client 1) and 3002 (client 2, no privileges), clan 5001
/// of an offline leader, and the clanless 3003 (client 3).
fn applicant_world() -> (World, [UnboundedReceiver<bytes::Bytes>; 3]) {
    let (mut world, ..) = quest_test_world();
    let rxs = [1, 2, 3].map(|n| ingame_player(&mut world, n, 3000 + n as i32, 0, 0, 0));
    install_clan(&mut world, 5000, &[3001, 3002]);
    install_clan(&mut world, 5001, &[3009]);
    (world, rxs)
}

/// 3003 applies to `clan_id`.
fn apply_to(world: &mut World, clan_id: i32) {
    clans::handle_request_pledge_waiting_apply(world, 3, &waiting_apply_body(0, clan_id, "hi"));
    assert!(world.recruit_applicants[&clan_id].contains_key(&3003));
}
