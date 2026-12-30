//! The sub-pledges — academy, royal guard and knights: creating and joining
//! one, graduation and its reward, sponsors, rename and reorganise.

use super::*;

fn reorganize_body(member_name: &str, new_pledge_type: i32, selected_member: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(1); // isMemberSelected
    w.write_string(member_name);
    w.write_i32(new_pledge_type);
    w.write_string(selected_member);
    w.into_bytes()
}

/// Salvation founds a unit on the first join (`Player.setPledgeType` →
/// `createSubPledge`): inviting into the academy creates an "ELITE" unit led
/// by the clan leader. The accept gives pledge type -1, power grade 9 and
/// pledge class 1 (the academy branch, from clan level 6). A type that is no `SUBUNIT_*` is dropped.
#[test]
fn academy_join_founds_the_unit() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 6;
    drain_db(&mut db_rx);

    clans::handle_request_join_pledge(&mut world, 1, &invite_body(3003, 12345));
    assert!(drain(&mut b_rx).is_empty(), "bogus type dropped");

    clans::handle_request_join_pledge(
        &mut world,
        1,
        &invite_body(3003, model::clan::SUBUNIT_ACADEMY),
    );
    drain(&mut b_rx);
    clans::handle_request_answer_join_pledge(&mut world, 2, &answer_body(1));
    let unit = &world.clans[&5000].sub_pledges[&model::clan::SUBUNIT_ACADEMY];
    assert_eq!((unit.name.as_str(), unit.leader_id), ("ELITE", 3001));
    let b = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!(
        (b.pledge_type, b.power_grade, b.pledge_class),
        (model::clan::SUBUNIT_ACADEMY, 9, 1)
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::InsertSubPledge {
            clan_id: 5000,
            pledge_type: -1,
            ..
        }
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateCharPledgeType {
            char_id: 3003,
            pledge_type: -1
        }
    )));
    assert_eq!(
        world.clans[&5000].sub_pledge_members_count(model::clan::SUBUNIT_ACADEMY),
        1
    );
}

/// Reorganize moves one member, founding the unit it names; a departing
/// captain vacates their unit's leader slot.
#[test]
fn reorganize_founds_the_unit_and_a_leaving_captain_vacates_it() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    let _c = ingame_player(&mut world, 3, 3005, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003, 3005]);
    world.clans.get_mut(&5000).unwrap().level = 7;
    drain_db(&mut db_rx);

    // Salvation moves only the named member (P3003 → 100); the selected
    // member (P3005) keeps its type.
    let p3005_type = world.clans[&5000].member(3005).unwrap().pledge_type;
    clans::handle_request_pledge_reorganize_member(
        &mut world,
        1,
        &reorganize_body("P3003", 100, "P3005"),
    );
    assert_eq!(world.clans[&5000].member(3003).unwrap().pledge_type, 100);
    assert_eq!(
        world.clans[&5000].member(3005).unwrap().pledge_type,
        p3005_type
    );
    let unit = &world.clans[&5000].sub_pledges[&100];
    assert_eq!((unit.name.as_str(), unit.leader_id), ("ELITE", 3001));

    // A captain (P3005) leaves the clan: Java clears the vacated captaincy.
    world
        .clans
        .get_mut(&5000)
        .unwrap()
        .sub_pledges
        .get_mut(&100)
        .unwrap()
        .leader_id = 3005;
    drain_db(&mut db_rx);
    clans::handle_request_withdrawal_pledge(&mut world, 3);
    assert_eq!(
        world.clans[&5000].sub_pledges[&100].leader_id, 0,
        "captaincy vacated on departure"
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateSubPledge {
            clan_id: 5000,
            pledge_type: 100,
            leader_id: 0,
            ..
        }
    )));
}

// --- G18 slice 7: crests ---

/// Put `oid` into clan 5000's academy at `joined_level`, as a real accept would.
fn put_in_academy(world: &mut World, oid: i32, joined_level: i32) {
    if let Some(c) = world.clans.get_mut(&5000)
        && let Some(m) = c.members.iter_mut().find(|m| m.char_id == oid)
    {
        m.pledge_type = model::clan::SUBUNIT_ACADEMY;
        m.power_grade = 9;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.pledge_type = model::clan::SUBUNIT_ACADEMY;
        p.power_grade = 9;
        p.lvl_joined_academy = joined_level;
    }
}

/// **Joining the academy stamps the level the reward is computed from.** It is
/// the *joining* level, not the graduating one, so it has to be captured here
/// or the reward is unknowable later.
#[test]
fn joining_the_academy_records_the_joining_level() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 5;
    world
        .objects
        .get_component_mut::<Player>(&3003)
        .unwrap()
        .level = 23;
    drain(&mut a_rx);
    drain_db(&mut db_rx);

    clans::handle_request_join_pledge(
        &mut world,
        1,
        &invite_body(3003, model::clan::SUBUNIT_ACADEMY),
    );
    drain(&mut b_rx);
    clans::handle_request_answer_join_pledge(&mut world, 2, &answer_body(1));

    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .lvl_joined_academy,
        23,
        "the level at join time is what the graduation reward reads"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::UpdateCharAcademyLevel {
                char_id: 3003,
                lvl_joined_academy: 23
            }
        )),
        "and it is persisted — it outlives the session"
    );

    // A main-pledge recruit is not an academy member.
    let mut c_rx = ingame_player(&mut world, 3, 3004, 0, 0, 0);
    clans::handle_request_join_pledge(&mut world, 1, &invite_body(3004, 0));
    drain(&mut c_rx);
    clans::handle_request_answer_join_pledge(&mut world, 3, &answer_body(1));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3004)
            .unwrap()
            .lvl_joined_academy,
        0
    );
}

/// **Graduation is the whole point of the academy**: the 2nd class transfer
/// pays the clan on a sliding scale, expels the graduate with *no* rejoin
/// penalty, and hands over the circlet.
#[test]
fn graduating_pays_the_clan_and_frees_the_graduate() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[2]);
    world.id_pool = 0x4300_0000..0x4300_0100;
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003]);
    put_in_academy(&mut world, 3003, 20);
    let before = world.clans[&5000].reputation_score;
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain_db(&mut db_rx);

    // Class 2 (gladiator) is in THIRD_CLASS_GROUP — Java's name for the
    // *2nd*-transfer classes.
    assert!(subclass::set_class_id(&mut world, 3003, 2));

    // 650 - (20 - 16) * 20 = 570.
    assert_eq!(
        world.clans[&5000].reputation_score - before,
        570,
        "the sliding reward scales off the joining level"
    );
    assert!(
        world.clans[&5000].member(3003).is_none(),
        "the graduate is expelled"
    );
    let p = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!(p.clan_id, 0);
    assert_eq!(p.lvl_joined_academy, 0, "no longer an academy member");
    assert_eq!(
        p.clan_join_expiry_time, 0,
        "and free to join another clan at once — the other half of the reward"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3003)
            .unwrap()
            .count_of(8181),
        1,
        "the Clan Academy Circlet"
    );
    let sms = ids_after_opcode(&drain(&mut b_rx), server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(sms.contains(
        &server_packets::sm_ids::CONGRATULATIONS_YOU_WILL_NOW_GRADUATE_FROM_THE_CLAN_ACADEMY_AND_LEAVE_YOUR_CURRENT_CLAN_YOU_CAN_NOW_JOIN_A_CLAN_WITHOUT_BEING_SUBJECT_TO_ANY_PENALTIES
    ));
    assert!(
        ids_after_opcode(&drain(&mut a_rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_HAS_BEEN_DISMISSED),
        "the clan is told"
    );
}

/// The reward brackets, at their edges. Java's three arms are not a clamp —
/// the middle formula would give a different number at both ends.
#[test]
fn the_graduation_reward_brackets_are_javas() {
    for (joined, expected) in [
        (10, 650),
        (16, 650),
        (17, 630),
        (38, 210),
        (39, 190),
        (45, 190),
    ] {
        let (mut world, ..) = quest_test_world();
        world
            .data
            .categories
            .insert_for_test("THIRD_CLASS_GROUP", &[2]);
        let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        let _rx2 = ingame_player(&mut world, 2, 3003, 0, 0, 0);
        install_clan(&mut world, 5000, &[3001, 3003]);
        put_in_academy(&mut world, 3003, joined);
        let before = world.clans[&5000].reputation_score;

        academy::graduate(&mut world, 3003);

        assert_eq!(
            world.clans[&5000].reputation_score - before,
            expected,
            "joined at {joined} → {expected} reputation"
        );
    }
}

/// **An academy member is a second-class citizen**: they cannot be re-ranked,
/// cannot be nominated leader, and their kills and deaths don't count for a
/// clan war. A full member (P3005) passes each time.
#[test]
fn academy_members_are_barred_from_rank_leadership_and_war() {
    use server_packets::sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER;

    const ENEMY: i32 = 3007;
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 3005, 0, 0, 0);
    let _d_rx = ingame_player(&mut world, 4, ENEMY, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003, 3005]);
    install_clan(&mut world, 5001, &[ENEMY]);
    put_in_academy(&mut world, 3003, 20);
    drain(&mut a_rx);

    let grade_of = |world: &World, oid: i32| world.clans[&5000].member(oid).unwrap().power_grade;
    let mut re_rank = |world: &mut World, name: &str| {
        let mut w = PacketWriter::new();
        w.write_string(name);
        w.write_i32(6);
        clans::handle_request_pledge_set_member_power_grade(world, 1, &w.into_bytes());
        ids_after_opcode(&drain(&mut a_rx), server_packets::opcodes::SYSTEM_MESSAGE)
    };
    assert!(
        re_rank(&mut world, "P3003")
            .contains(&THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER)
    );
    assert_eq!(grade_of(&world, 3003), 9, "still rank 9");
    re_rank(&mut world, "P3005");
    assert_eq!(grade_of(&world, 3005), 6, "a full member is re-ranked");

    let mut nominate = |world: &mut World, name: &str| {
        handle_request_bypass_to_server(
            world,
            1,
            &bypass_body(&format!("npc_{NPC_OID}_change_clan_leader {name}")),
        );
        ids_after_opcode(&drain(&mut a_rx), server_packets::opcodes::SYSTEM_MESSAGE)
    };
    assert!(
        nominate(&mut world, "P3003")
            .contains(&THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER)
    );
    assert_eq!(world.clans[&5000].new_leader_id, 0, "not nominated");
    nominate(&mut world, "P3005");
    assert_eq!(world.clans[&5000].new_leader_id, 3005);

    world.clan_wars.push(model::clan::ClanWar::new(
        5000,
        5001,
        model::clan::ClanWarState::Mutual,
        1,
    ));
    // A mutual war counts victims above level 4 only.
    for oid in [3003, 3005, ENEMY] {
        set_level(&mut world, oid, 40);
    }
    let kills = |world: &World| {
        let war = clans::war_between(world, 5000, 5001).unwrap();
        (war.attacker_kills, war.attacked_kills)
    };
    clans::clan_war_on_kill(&mut world, 3003, ENEMY);
    clans::clan_war_on_kill(&mut world, ENEMY, 3003);
    assert_eq!(kills(&world), (0, 0), "neither their kill nor their death");
    clans::clan_war_on_kill(&mut world, 3005, ENEMY);
    clans::clan_war_on_kill(&mut world, ENEMY, 3005);
    assert_eq!(kills(&world), (1, 1), "a full member's do");
}

/// Sponsor pairing: the packet names the two players in either order and the
/// academy side becomes the apprentice. Both rows are written immediately.
#[test]
fn a_sponsor_can_be_paired_and_unpaired() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 3005, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003, 3005]);
    put_in_academy(&mut world, 3003, 20);
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain_db(&mut db_rx);

    // Deliberately "wrong" order: the sponsor first, the apprentice second.
    let pair = |set: i32, sponsor: &str| {
        let mut w = PacketWriter::new();
        w.write_i32(set);
        w.write_string(sponsor);
        w.write_string("P3003");
        w.into_bytes()
    };
    academy::handle_set_academy_master(&mut world, 1, &pair(1, "P3001"));

    let sponsor = world.objects.get_component::<Player>(&3001).unwrap();
    let apprentice = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!(
        (sponsor.apprentice, sponsor.sponsor),
        (3003, 0),
        "the non-academy side sponsors"
    );
    assert_eq!(
        (apprentice.apprentice, apprentice.sponsor),
        (0, 3001),
        "…and the academy side is the apprentice, whichever order they arrived in"
    );
    let cmds = drain_db(&mut db_rx);
    assert_eq!(
        cmds.iter()
            .filter(|c| matches!(c, db::DbCommand::UpdateCharApprenticeSponsor { .. }))
            .count(),
        2,
        "both rows are written at once — Java: 'both must match'"
    );
    assert!(
        ids_after_opcode(&drain(&mut b_rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::S2_HAS_BEEN_DESIGNATED_AS_THE_APPRENTICE_OF_CLAN_MEMBER_S1
        )
    );

    // The apprentice cannot take a second sponsor while the first stands.
    drain(&mut a_rx);
    academy::handle_set_academy_master(&mut world, 1, &pair(1, "P3005"));
    assert_eq!(
        texts(&drain(&mut a_rx)),
        ["Remove previous connections first."]
    );
    let links = |world: &World, oid: i32| {
        let p = world.objects.get_component::<Player>(&oid).unwrap();
        (p.apprentice, p.sponsor)
    };
    assert_eq!(links(&world, 3001), (3003, 0), "unchanged");
    assert_eq!(links(&world, 3003), (0, 3001), "unchanged");
    assert_eq!(links(&world, 3005), (0, 0), "not paired");
    assert!(drain_db(&mut db_rx).is_empty(), "and nothing is stored");

    // Unpair.
    academy::handle_set_academy_master(&mut world, 1, &pair(0, "P3001"));
    let sponsor = world.objects.get_component::<Player>(&3001).unwrap();
    let apprentice = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!((sponsor.apprentice, sponsor.sponsor), (0, 0));
    assert_eq!((apprentice.apprentice, apprentice.sponsor), (0, 0));
}

/// Leaving the clan clears the academy trio — otherwise a graduate's next clan
/// would inherit a phantom sponsor, and `isAcademyMember()` would stay true.
#[test]
fn leaving_the_clan_clears_the_academy_state() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let _a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003]);
    put_in_academy(&mut world, 3003, 20);
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_string("P3001");
    w.write_string("P3003");
    academy::handle_set_academy_master(&mut world, 1, &w.into_bytes());
    drain(&mut b_rx);
    drain_db(&mut db_rx);

    clans::handle_request_withdrawal_pledge(&mut world, 2);

    let p = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!(p.lvl_joined_academy, 0, "no longer an academy member");
    assert_eq!((p.apprentice, p.sponsor), (0, 0), "mentorship broken");
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .apprentice,
        0,
        "…on the sponsor's side too"
    );
}
