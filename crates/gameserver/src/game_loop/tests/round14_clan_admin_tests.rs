//! Round 14, network batch 7: clan administration, crests and alliances —
//! the clan rank in the pledge windows, the war tab's timer and progress,
//! `AskJoinAlly`'s alliance name, the ally window's message run, ally-crest
//! persistence and dissolution, crest replacement and length handling, rank
//! privileges on a re-rank, and the sponsor links of an offline member.

use super::*;

use crate::game_loop::clans;
use crate::game_loop::clans::academy;
use commons::network::PacketReader;
use commons::util::now_millis;

fn install_clan(world: &mut World, clan_id: i32, member_oids: &[i32]) {
    let mut clan = test_clan(clan_id, member_oids[0]);
    clan.level = 1;
    clan.members = member_oids
        .iter()
        .map(|&o| {
            let mut m = clan_member_p(o);
            if o == member_oids[0] {
                m.power_grade = 1;
            }
            m
        })
        .collect();
    world.clans.insert(clan_id, clan);
    for (i, &oid) in member_oids.iter().enumerate() {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_id = clan_id;
            p.clan_leader = i == 0;
            p.clan_privs = if i == 0 {
                model::clan::ALL_CLAN_PRIVILEGES
            } else {
                0
            };
        }
    }
}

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

fn crest_body(data: &[u8]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(data.len() as i32);
    w.write_bytes(data);
    w.into_bytes()
}

fn length_only_body(length: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(length);
    w.into_bytes()
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

// ---------------------------------------------------------------------------
// Clan rank
// ---------------------------------------------------------------------------

/// `ClanTable.getClanRank`: 0 below level 3, else 1 + the clans above (a
/// higher level, or the same level with at least as much reputation). The
/// pledge windows write it after the fort id.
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

    // The windows read the cache `updateClanRanks` fills (round 23).
    clans::update_clan_ranks(&mut world);
    let pkt = server_packets::pledge_show_info_update(
        world.server_id(),
        &world.clans[&5000],
        clans::pledge_standing(&world, 5000),
    );
    // opcode, clan id, server id, crest, level, castle, 0, hideout, fort, rank
    let mut r = PacketReader::new(&pkt[1..]);
    for _ in 0..8 {
        r.read_i32().unwrap();
    }
    assert_eq!(r.read_i32().unwrap(), 3, "PledgeShowInfoUpdate rank");
}

// ---------------------------------------------------------------------------
// War tab
// ---------------------------------------------------------------------------

/// `calculateWarProgress` bands the kill difference: ≤ −50, ≤ −20, ≤ 19,
/// ≤ 49, above. `getRemainingTime` is the seconds left of the 7-day window.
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

/// `PledgeReceiveWarList` writes the progress ordinal where the port wrote a
/// zero, and a countdown rather than the window's end stamp.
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
        now_millis() - 86_400_000,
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
    let mut r = PacketReader::new(&pkt[3..]);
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

// ---------------------------------------------------------------------------
// Alliances
// ---------------------------------------------------------------------------

/// `AskJoinAlly` names the inviter's alliance in its second field.
#[test]
fn an_alliance_invite_names_the_alliance() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    ally(&mut world, &[5000]);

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
}

/// Accepting stores the inherited ally crest on the joining clan's row
/// (`changeAllyCrest(id, true)`), and the inviter hears the alliance line,
/// not Java's placeholder friend-list message.
#[test]
fn a_joining_clan_stores_its_ally_crest_and_the_inviter_hears_the_alliance_line() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    install_clan(&mut world, 5001, &[3003]);
    ally(&mut world, &[5000]);
    world.clans.get_mut(&5000).unwrap().ally_crest_id = 77;

    clans::handle_request_join_ally(&mut world, 1, &int_body(3003));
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
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3003)
            .unwrap()
            .ally_crest_id,
        0
    );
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

// ---------------------------------------------------------------------------
// Crests
// ---------------------------------------------------------------------------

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

/// A negative crest length throws in Java's `readImpl`: the packet is
/// dropped. The port read it as an empty crest, i.e. a delete.
#[test]
fn a_negative_crest_length_deletes_nothing() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    ally(&mut world, &[5000]);
    clans::handle_request_set_pledge_crest(&mut world, 1, &crest_body(&[1; 64]));
    clans::handle_request_ex_set_pledge_crest_large(&mut world, 1, &crest_body(&[3; 100]));
    clans::handle_request_set_ally_crest(&mut world, 1, &crest_body(&[5; 50]));
    let before = {
        let c = &world.clans[&5000];
        (c.crest_id, c.crest_large_id, c.ally_crest_id)
    };

    clans::handle_request_set_pledge_crest(&mut world, 1, &length_only_body(-1));
    clans::handle_request_ex_set_pledge_crest_large(&mut world, 1, &length_only_body(-1));
    clans::handle_request_set_ally_crest(&mut world, 1, &length_only_body(-1));
    let c = &world.clans[&5000];
    assert_eq!((c.crest_id, c.crest_large_id, c.ally_crest_id), before);
}

/// An oversized pledge or ally crest is answered with its size message
/// (Java's `runImpl` sees the length its `readImpl` skipped).
#[test]
fn an_oversized_crest_is_answered() {
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    ally(&mut world, &[5000]);
    drain(&mut a_rx);

    clans::handle_request_set_pledge_crest(&mut world, 1, &length_only_body(300));
    clans::handle_request_set_ally_crest(&mut world, 1, &length_only_body(200));
    let ids = sm_ids_of(&drain(&mut a_rx));
    assert_eq!(
        ids,
        vec![
            server_packets::sm_ids::THE_SIZE_OF_THE_IMAGE_FILE_IS_INAPPROPRIATE_PLEASE_ADJUST_TO_16X12_PIXELS,
            server_packets::sm_ids::PLEASE_ADJUST_THE_IMAGE_SIZE_TO_8X12,
        ]
    );
    assert!(world.crests.is_empty());
}

// ---------------------------------------------------------------------------
// Ranks
// ---------------------------------------------------------------------------

/// A re-ranked online member takes the new rank's privileges now (Java left
/// the old mask until a relog).
#[test]
fn a_rerank_applies_the_new_ranks_privileges() {
    let (mut world, _db, _l) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3003, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003]);
    world
        .clans
        .get_mut(&5000)
        .unwrap()
        .rank_privs
        .insert(4, model::clan::CL_JOIN_CLAN);

    let mut w = PacketWriter::new();
    w.write_string("P3003");
    w.write_i32(4);
    clans::handle_request_pledge_set_member_power_grade(&mut world, 1, &w.into_bytes());
    let p = world.objects.get_component::<Player>(&3003).unwrap();
    assert_eq!(
        (p.power_grade, p.clan_privs),
        (4, model::clan::CL_JOIN_CLAN)
    );
}

/// Only the nine ranks are stored; Java grew a tenth from any number the
/// client sent.
#[test]
fn a_rank_outside_one_to_nine_is_not_stored() {
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001]);
    drain(&mut a_rx);

    let mut w = PacketWriter::new();
    w.write_i32(12);
    w.write_i32(2);
    w.write_i32(0xFF);
    clans::handle_request_pledge_power(&mut world, 1, &w.into_bytes());
    assert!(world.clans[&5000].rank_privs.is_empty());
    assert!(
        drain(&mut a_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MANAGE_PLEDGE_POWER),
        "still answered"
    );
}

// ---------------------------------------------------------------------------
// Sponsors
// ---------------------------------------------------------------------------

/// The pairing refusal reads an offline member's links from the roster
/// (`ClanMember.getSponsor()`), not as empty.
#[test]
fn an_offline_members_sponsor_link_blocks_a_new_pairing() {
    let (mut world, _db, _l) = quest_test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3003, 3005]);
    {
        let c = world.clans.get_mut(&5000).unwrap();
        c.members
            .iter_mut()
            .find(|m| m.char_id == 3003)
            .unwrap()
            .sponsor = 3005;
        c.members
            .iter_mut()
            .find(|m| m.char_id == 3005)
            .unwrap()
            .apprentice = 3003;
    }
    drain(&mut a_rx);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_string("P3001");
    w.write_string("P3003");
    academy::handle_set_academy_master(&mut world, 1, &w.into_bytes());
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .apprentice,
        0,
        "refused: the offline apprentice already has a sponsor"
    );
    assert!(sm_ids_of(&drain(&mut a_rx)).contains(&server_packets::sm_ids::S1_2));
}
