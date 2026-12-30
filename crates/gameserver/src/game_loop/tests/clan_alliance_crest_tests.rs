//! Alliances and crests: `AskJoinAlly`'s alliance name, the ally window's
//! message run, ally-crest persistence and dissolution, crest replacement and
//! length handling.

use super::clans_tests::install_clan;
use super::*;

use crate::game_loop::clans;
use commons::network::PacketReader;

/// Put `clans` into one alliance led by the first, the online members' ally
/// fields included.
fn ally(world: &mut World, clans: &[i32]) {
    for &cid in clans {
        let c = world.clans.get_mut(&cid).unwrap();
        c.ally_id = clans[0];
        c.ally_name = "Pact".into();
        let members: Vec<i32> = c.members.iter().map(|m| m.char_id).collect();
        for oid in members {
            if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
                p.ally_id = clans[0];
            }
        }
    }
}

/// `AskJoinAlly` names the inviter's alliance in its second field. Accepting
/// stores the inherited ally crest on the joining clan's row
/// (`changeAllyCrest(id, true)`), and the inviter hears the alliance line, not
/// Java's placeholder friend-list message.
#[test]
fn an_alliance_invite_is_asked_and_accepted() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    ally(&mut world, &[5000]);
    world.clans.get_mut(&5000).unwrap().ally_crest_id = 77;

    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
    let pkts = drain(&mut b_rx);
    let ask = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::ASK_JOIN_ALLIANCE)
        .expect("AskJoinAlly");
    let mut r = PacketReader::new(&ask[1..]);
    assert_eq!(r.read_i32().unwrap(), 3001);
    assert_eq!(r.read_string().unwrap(), "Pact");
    assert_eq!(r.read_string().unwrap(), "");
    assert_eq!(r.read_string().unwrap(), "P3001");
    drain(&mut a_rx);
    drain_db(&mut db_rx);
    clans::handle_request_answer_join_ally(&mut world, 2, &int_body(1));
    assert_eq!(world.clans[&5001].ally_crest_id, 77);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanAllyCrestSelf {
            clan_id: 5001,
            ally_crest_id: 77
        }
    )));
    let ids = sm_ids_of(&drain(&mut a_rx));
    assert!(ids.contains(&server_packets::sm_ids::YOU_HAVE_INVITED_SOMEONE_TO_YOUR_ALLIANCE));
    assert!(!ids.contains(
        &server_packets::sm_ids::THAT_PERSON_HAS_BEEN_SUCCESSFULLY_ADDED_TO_YOUR_FRIEND_LIST
    ));
}

/// Leaving clears the ally crest on the leaver's stored row too.
#[test]
fn leaving_an_alliance_clears_the_stored_ally_crest() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    ally(&mut world, &[5000, 5001]);
    for clan in [5000, 5001] {
        world.clans.get_mut(&clan).unwrap().ally_crest_id = 77;
    }
    drain_db(&mut db_rx);

    clans::handle_ally_leave(&mut world, 2);
    assert_eq!(world.clans[&5001].ally_crest_id, 0, "the leaver's is gone");
    assert_eq!(
        world.clans[&5000].ally_crest_id, 77,
        "the alliance keeps it"
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanAllyCrestSelf {
            clan_id: 5001,
            ally_crest_id: 0
        }
    )));
}

/// `RequestAllyInfo`: "Clan Information" once, an `EMPTY_4` rule between
/// clans, `EMPTY_5` to close; outside an alliance, SM 465.
#[test]
fn the_ally_window_lists_clans_between_rules() {
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut c_rx = ingame_player(&mut world, 3, 3009, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    install_clan(&mut world, 5002, &[3009]);
    drain(&mut c_rx);

    clans::handle_request_ally_info(&world, 3);
    assert_eq!(
        sm_ids_of(&drain(&mut c_rx)),
        vec![server_packets::sm_ids::YOU_ARE_NOT_CURRENTLY_ALLIED_WITH_ANY_CLANS]
    );

    ally(&mut world, &[5000, 5001]);
    drain(&mut a_rx);
    clans::handle_request_ally_info(&world, 1);
    let ids = sm_ids_of(&drain(&mut a_rx));
    let info = ids
        .iter()
        .filter(|&&i| i == server_packets::sm_ids::CLAN_INFORMATION)
        .count();
    let rules = ids
        .iter()
        .filter(|&&i| i == server_packets::sm_ids::EMPTY_4)
        .count();
    assert_eq!((info, rules), (1, 1), "two clans: one header, one rule");
    assert_eq!(ids.last(), Some(&server_packets::sm_ids::EMPTY_5));
}

/// Dissolving drops the alliance crest from the table and from every former
/// member, not only the leader clan.
#[test]
fn dissolving_an_alliance_drops_its_crest_everywhere() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    ally(&mut world, &[5000, 5001]);
    world.crests.insert(
        40,
        model::clan::Crest {
            id: 40,
            data: vec![1; 8],
            kind: model::clan::CREST_TYPE_ALLY,
        },
    );
    world.next_crest_id = 45;
    for cid in [5000, 5001] {
        world.clans.get_mut(&cid).unwrap().ally_crest_id = 40;
    }
    drain_db(&mut db_rx);

    clans::handle_dissolve_ally(&mut world, 1, 3001);
    assert_eq!(world.clans[&5000].ally_crest_id, 0);
    assert_eq!(world.clans[&5001].ally_crest_id, 0, "the former member too");
    assert_eq!(world.player(3003).ally_crest_id, 0);
    assert!(!world.crests.contains_key(&40));
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::DeleteCrest { id: 40 }))
    );
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateAllyCrestForAlliance {
            ally_id: 5000,
            ally_crest_id: 0
        }
    )));
}

/// `changeClanCrest`/`changeLargeCrest`/`changeAllyCrest` drop the crest they
/// replace.
#[test]
fn replacing_a_crest_drops_the_old_one() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    ally(&mut world, &[5000]);

    clans::handle_request_set_pledge_crest(&mut world, 1, &crest_body(&[1; 64]));
    let first = world.clans[&5000].crest_id;
    clans::handle_request_set_pledge_crest(&mut world, 1, &crest_body(&[2; 64]));
    let second = world.clans[&5000].crest_id;
    assert_ne!(first, second);
    assert!(!world.crests.contains_key(&first), "small crest replaced");
    assert!(world.crests.contains_key(&second));

    clans::handle_request_ex_set_pledge_crest_large(&mut world, 1, &crest_body(&[3; 100]));
    let first = world.clans[&5000].crest_large_id;
    clans::handle_request_ex_set_pledge_crest_large(&mut world, 1, &crest_body(&[4; 100]));
    assert!(!world.crests.contains_key(&first), "large crest replaced");

    clans::handle_request_set_ally_crest(&mut world, 1, &crest_body(&[5; 50]));
    let first = world.clans[&5000].ally_crest_id;
    clans::handle_request_set_ally_crest(&mut world, 1, &crest_body(&[6; 50]));
    assert_ne!(world.clans[&5000].ally_crest_id, first);
    assert!(!world.crests.contains_key(&first), "ally crest replaced");
}

/// A crest whose length is off changes nothing. A negative one throws in
/// Java's `readImpl`: the packet is dropped (the port read it as an empty
/// crest, i.e. a delete). An oversized pledge or ally crest is answered with
/// its size message (Java's `runImpl` sees the length its `readImpl` skipped).
#[test]
fn a_crest_of_a_bad_length_changes_nothing() {
    use server_packets::sm_ids as sm;
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    ally(&mut world, &[5000]);

    type Upload = fn(&mut World, u32, &[u8]);
    let pledge: Upload = clans::handle_request_set_pledge_crest;
    let large: Upload = clans::handle_request_ex_set_pledge_crest_large;
    let alliance: Upload = clans::handle_request_set_ally_crest;
    for (upload, len) in [(pledge, 64), (large, 100), (alliance, 50)] {
        upload(&mut world, 1, &crest_body(&vec![1; len]));
    }
    let crests = |world: &World| {
        let c = &world.clans[&5000];
        let ids = [c.crest_id, c.crest_large_id, c.ally_crest_id];
        assert!(ids.iter().all(|id| world.crests.contains_key(id)));
        (ids, world.crests.len())
    };
    let before = crests(&world);
    for (label, upload, length, answer) in [
        ("negative pledge crest", pledge, -1, None),
        ("negative large crest", large, -1, None),
        ("negative ally crest", alliance, -1, None),
        (
            "oversized pledge crest",
            pledge,
            300,
            Some(sm::THE_SIZE_OF_THE_IMAGE_FILE_IS_INAPPROPRIATE_PLEASE_ADJUST_TO_16X12_PIXELS),
        ),
        (
            "oversized ally crest",
            alliance,
            200,
            Some(sm::PLEASE_ADJUST_THE_IMAGE_SIZE_TO_8X12),
        ),
    ] {
        drain(&mut a_rx);
        upload(&mut world, 1, &int_body(length));
        assert_eq!(crests(&world), before, "{label}");
        assert_eq!(
            sm_ids_of(&drain(&mut a_rx)),
            Vec::from_iter(answer),
            "{label}"
        );
    }
}
