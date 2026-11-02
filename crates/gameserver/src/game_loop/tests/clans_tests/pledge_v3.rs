//! Essence's Pledge V3: clan exp and level, the rank, the announcement, the
//! enemy list, and the alliance window.

use super::*;
use crate::game_loop::clans::pledge_v3;
use crate::network::server_packets::opcodes;

const A: i32 = 3001;
const B: i32 = 3003;
const A_CLAN: i32 = 5000;
const B_CLAN: i32 = 5001;

fn ex_of(pkts: &[Vec<u8>], sub: i16) -> Option<Vec<u8>> {
    pkts.iter().find(|p| is_ex(p, sub)).cloned()
}

fn int_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

fn sized(text: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_sized_string(text);
    w.into_bytes()
}

fn sms(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, opcodes::SYSTEM_MESSAGE)
}

fn two_clans() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = quest_test_world();
    let a_rx = ingame_player(&mut world, 1, A, 0, 0, 0);
    let b_rx = ingame_player(&mut world, 2, B, 0, 0, 0);
    install_clan(&mut world, A_CLAN, &[A]);
    install_clan(&mut world, B_CLAN, &[B]);
    (world, a_rx, b_rx)
}

/// `getClanRank`: 0 below level 3; otherwise one plus every clan of a higher
/// level, or of the same level and no less reputation (so a tie ranks both
/// clans below each other).
#[test]
fn clans_rank_by_level_then_reputation() {
    let (mut world, ..) = quest_test_world();
    for (id, level, rep) in [(1, 2, 999), (2, 5, 100), (3, 5, 100), (4, 6, 0), (5, 5, 50)] {
        install_clan(&mut world, id, &[9000 + id]);
        let c = world.clans.get_mut(&id).unwrap();
        c.level = level;
        c.reputation_score = rep;
    }
    pledge_v3::update_clan_ranks(&mut world);
    let rank = |id| world.clans[&id].rank;
    assert_eq!(
        (rank(1), rank(2), rank(3), rank(4), rank(5)),
        (0, 3, 3, 1, 4)
    );
}

/// `addExp`: the exp and the V3 window, one level once the next level's exp
/// is reached (`ExPledgeLevelUp`, then the SM), and the member's all-time and
/// weekly contributions (both written from the all-time one). Past the top
/// level's exp only the contribution moves.
#[test]
fn clan_exp_levels_the_clan_and_credits_the_member() {
    let (mut world, mut a_rx, _b) = two_clans();
    world.clans.get_mut(&A_CLAN).unwrap().exp = 999;
    drain(&mut a_rx);

    pledge_v3::add_exp(&mut world, A_CLAN, A, 1);
    let pkts = drain(&mut a_rx);
    let info = ex_of(&pkts, opcodes::EX_PLEDGE_V3_INFO).expect("ExPledgeV3Info");
    assert_eq!(int_at(&info, 3), 1000);
    let level_up = ex_of(&pkts, opcodes::EX_PLEDGE_LEVEL_UP).expect("ExPledgeLevelUp");
    assert_eq!(int_at(&level_up, 3), 2);
    assert!(sms(&pkts).contains(&server_packets::sm_ids::YOUR_CLAN_S_LEVEL_HAS_INCREASED));
    assert_eq!(world.clans[&A_CLAN].level, 2);

    {
        let vars = &mut world.clans.get_mut(&A_CLAN).unwrap().vars;
        vars.set("CONTRIBUTION_WEEKLY_3001", 0);
    }
    pledge_v3::add_exp(&mut world, A_CLAN, A, 5);
    let vars = &world.clans[&A_CLAN].vars;
    assert_eq!(
        (
            vars.get_int("CONTRIBUTION_3001"),
            vars.get_int("CONTRIBUTION_WEEKLY_3001")
        ),
        (6, 6)
    );

    world.clans.get_mut(&A_CLAN).unwrap().exp = 19_999_999;
    pledge_v3::add_exp(&mut world, A_CLAN, A, 2);
    assert_eq!(world.clans[&A_CLAN].exp, 19_999_999);
    assert_eq!(world.clans[&A_CLAN].vars.get_int("CONTRIBUTION_3001"), 8);
}

/// Any member sets the announcement; the window shows it with its tags
/// stripped. `RequestExPledgeV3Info` answers the window, the war list page
/// and the Monster Arena stage.
#[test]
fn the_announcement_and_the_v3_window() {
    let (mut world, mut a_rx, _b) = two_clans();
    world.clans.get_mut(&A_CLAN).unwrap().exp = 4321;
    crate::game_loop::upkeep::global_vars::set(&mut world, "MA_C5000", 3);
    drain(&mut a_rx);

    let mut body = sized("<b>Hunt</b> at 8");
    body.push(1);
    pledge_v3::handle_set_announce(&mut world, 1, &body);
    assert_eq!(
        world.clan_notices[&A_CLAN],
        (true, "<b>Hunt</b> at 8".to_string())
    );
    let info = ex_of(&drain(&mut a_rx), opcodes::EX_PLEDGE_V3_INFO).expect("broadcast");
    assert_eq!(&info[11..], &[sized("Hunt at 8"), vec![1]].concat()[..]);

    pledge_v3::handle_v3_info(&mut world, 1, &[0]);
    let pkts = drain(&mut a_rx);
    assert_eq!(
        int_at(&ex_of(&pkts, opcodes::EX_PLEDGE_V3_INFO).unwrap(), 3),
        4321
    );
    assert!(ex_of(&pkts, opcodes::EX_PLEDGE_RECEIVE_WAR_LIST).is_some());
    let raid = ex_of(&pkts, opcodes::EX_PLEDGE_CLASSIC_RAID_INFO).unwrap();
    assert_eq!((int_at(&raid, 3), int_at(&raid, 7)), (3, 5));
}

/// `RequestExPledgeEnemyRegister` declares with no level or size gate and
/// lists the war for the declaring side only. Registering back marks the
/// declarer as answered, which alone does not make the war mutual; the
/// declarer registering again is refused.
#[test]
fn registering_an_enemy_declares_war() {
    let (mut world, mut a_rx, mut b_rx) = two_clans();
    drain(&mut a_rx);
    drain(&mut b_rx);

    pledge_v3::handle_enemy_register(&mut world, 1, &sized("clan5001"));
    let war = clans::war_between(&world, A_CLAN, B_CLAN).expect("declared");
    assert_eq!(
        (war.attacker_id, war.state),
        (A_CLAN, model::clan::ClanWarState::BloodDeclaration)
    );
    let a_pkts = drain(&mut a_rx);
    let list = ex_of(&a_pkts, opcodes::EX_PLEDGE_ENEMY_INFO_LIST).unwrap();
    assert_eq!((int_at(&list, 3), int_at(&list, 11)), (1, B_CLAN));
    assert!(sms(&a_pkts).contains(&server_packets::sm_ids::YOU_HAVE_DECLARED_A_CLAN_WAR_WITH_S1));
    let b_list = ex_of(&drain(&mut b_rx), opcodes::EX_PLEDGE_ENEMY_INFO_LIST).unwrap();
    assert_eq!(int_at(&b_list, 3), 0, "not yet the attacked side's enemy");

    pledge_v3::handle_enemy_register(&mut world, 2, &sized("Clan5000"));
    let war = clans::war_between(&world, A_CLAN, B_CLAN).unwrap();
    assert_eq!(war.state, model::clan::ClanWarState::BloodDeclaration);
    assert!(war.attacker_declared);

    drain(&mut a_rx);
    pledge_v3::handle_enemy_register(&mut world, 1, &sized("Clan5001"));
    assert!(sms(&drain(&mut a_rx)).contains(
        &server_packets::sm_ids::YOU_HAVE_ALREADY_BEEN_AT_WAR_WITH_THE_S1_CLAN_5_DAYS_MUST_PASS_BEFORE_YOU_CAN_DECLARE_WAR_AGAIN
    ));

    // A member without the war privilege.
    let mut c_rx = ingame_player(&mut world, 3, 3005, 0, 0, 0);
    install_clan(&mut world, 5002, &[3010, 3005]);
    pledge_v3::handle_enemy_register(&mut world, 3, &sized("Clan5000"));
    assert!(
        sms(&drain(&mut c_rx)).contains(&server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT)
    );
}

/// `RequestExPledgeEnemyDelete`: an unknown clan, a clan not at war, then the
/// war ended for 500 reputation and both lists refreshed.
#[test]
fn deleting_an_enemy_ends_the_war() {
    let (mut world, mut a_rx, mut b_rx) = two_clans();
    let id_body = |id: i32| id.to_le_bytes().to_vec();
    pledge_v3::handle_enemy_delete(&mut world, 1, &id_body(7777));
    assert!(sms(&drain(&mut a_rx)).contains(&server_packets::sm_ids::THE_CLAN_IS_NOT_FOUND_2));
    pledge_v3::handle_enemy_delete(&mut world, 1, &id_body(B_CLAN));
    assert!(sms(&drain(&mut a_rx)).contains(
        &server_packets::sm_ids::ENTER_THE_NAME_OF_THE_CLAN_YOU_WISH_TO_END_THE_WAR_WITH
    ));

    pledge_v3::handle_enemy_register(&mut world, 1, &sized("Clan5001"));
    drain(&mut a_rx);
    drain(&mut b_rx);
    pledge_v3::handle_enemy_delete(&mut world, 2, &id_body(A_CLAN));
    assert!(clans::war_between(&world, A_CLAN, B_CLAN).is_none());
    assert_eq!(world.clans[&B_CLAN].reputation_score, -500);
    for rx in [&mut a_rx, &mut b_rx] {
        let list = ex_of(&drain(rx), opcodes::EX_PLEDGE_ENEMY_INFO_LIST).unwrap();
        assert_eq!(int_at(&list, 3), 0);
    }
}

/// Essence's `AllyCreate`: its own refusals answer `ExAllianceCreateResult(0)`;
/// a created alliance answers 1.
#[test]
fn the_alliance_window_answers_its_result() {
    let (mut world, mut a_rx, _b) = two_clans();
    let body = |name: &str| [0i32.to_le_bytes().to_vec(), sized(name)].concat();
    let result = |pkts: &[Vec<u8>]| ex_of(pkts, opcodes::EX_ALLIANCE_CREATE).map(|p| int_at(&p, 3));

    let mut lone_rx = ingame_player(&mut world, 3, 3009, 0, 0, 0);
    clans::alliance::handle_alliance_create(&mut world, 3, &body("Wolves"));
    let pkts = drain(&mut lone_rx);
    assert!(sms(&pkts).contains(&server_packets::sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_2));
    assert_eq!(result(&pkts), Some(0));

    world.clans.get_mut(&A_CLAN).unwrap().level = 5;
    drain(&mut a_rx);
    clans::alliance::handle_alliance_create(&mut world, 1, &body("Wolves"));
    assert_eq!(world.clans[&A_CLAN].ally_name, "Wolves");
    assert_eq!(result(&drain(&mut a_rx)), Some(1));

    clans::alliance::handle_alliance_create(&mut world, 1, &body("Bears"));
    let pkts = drain(&mut a_rx);
    assert!(sms(&pkts).contains(&server_packets::sm_ids::YOU_ALREADY_BELONG_TO_ANOTHER_ALLIANCE));
    assert_eq!(result(&pkts), Some(0));
}

/// The clan exp item turns into clan exp as it arrives, and is gone 100 ms
/// later.
#[test]
fn the_clan_exp_item_becomes_clan_exp() {
    let (mut world, _a, _b) = two_clans();
    let template = dist::items()
        .get(crate::data::item_data::CLAN_EXP_ID)
        .unwrap()
        .clone();
    world.data.item_data.insert_for_test(template);

    crate::game_loop::character::inventory::add_inventory_item(
        &mut world,
        A,
        crate::data::item_data::CLAN_EXP_ID,
        40,
    );
    assert_eq!(world.clans[&A_CLAN].exp, 40);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(100));
    assert_eq!(
        crate::game_loop::character::inventory::count_of(
            &world,
            A,
            crate::data::item_data::CLAN_EXP_ID
        ),
        0
    );
}
