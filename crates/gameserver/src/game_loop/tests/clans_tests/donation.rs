//! Essence's clan donations: the window, the three kinds of donation, the
//! critical mail, the contribution list and the daily reset.

use super::*;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::clans::pledge_donation;
use crate::model::components::player::{
    CLAN_DONATION_POINTS, CLAN_JOIN_TIME, HONOR_COINS, PlayerVariables,
};
use crate::network::server_packets::opcodes;

const A: i32 = 3001;
const B: i32 = 3003;
const OFFLINE: i32 = 3999;
const CLAN: i32 = 5000;

fn donation_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _l) = quest_test_world();
    for id in [ADENA_ID, LCOIN_ID, 95672] {
        let template = dist::items().get(id).unwrap().clone();
        world.data.item_data.insert_for_test(template);
    }
    let a_rx = ingame_player(&mut world, 1, A, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, B, 50, 0, 0);
    install_clan(&mut world, CLAN, &[A, B]);
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .members
        .push(clan_member_p(OFFLINE));
    (world, db_rx, a_rx)
}

fn var(world: &World, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&A)
        .and_then(|v| v.get_str(key).map(str::to_string))
}

fn ex_of(pkts: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    pkts.iter().filter(|p| is_ex(p, sub)).cloned().collect()
}

fn int_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

/// `ExPledgeDonationRequest`'s (type, success, points left).
fn request_line(pkt: &[u8]) -> (u8, i32, i32) {
    (pkt[3], int_at(pkt, 4), int_at(pkt, pkt.len() - 4))
}

/// Adena: 100 000 for 50 clan exp, credited to the donor; a point is spent,
/// and the window refreshes (the info's flag is `!accepted`, so 0).
#[test]
fn an_adena_donation_becomes_clan_exp() {
    let (mut world, _db, mut a_rx) = donation_world();
    give_item(&mut world, A, 9_000_001, ADENA_ID, 150_000);
    drain(&mut a_rx);

    pledge_donation::handle_donation_request(&mut world, 1, &[0]);
    let clan = &world.clans[&CLAN];
    assert_eq!(clan.exp, 50);
    assert_eq!(clan.vars.get_int("CONTRIBUTION_3001"), 50);
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, A, ADENA_ID),
        50_000
    );
    assert_eq!(var(&world, CLAN_DONATION_POINTS).as_deref(), Some("2"));
    let pkts = drain(&mut a_rx);
    let requests = ex_of(&pkts, opcodes::EX_PLEDGE_DONATION_REQUEST);
    assert_eq!(
        requests.iter().map(|p| request_line(p)).collect::<Vec<_>>(),
        vec![(0, 1, 2)]
    );
    let info = &ex_of(&pkts, opcodes::EX_PLEDGE_DONATION_INFO)[0];
    assert_eq!((int_at(info, 3), info[7]), (2, 0));
}

/// A short purse answers the failure, then Java runs on: the point is spent
/// and success is reported too. No exp moves.
#[test]
fn a_failed_donation_still_spends_a_point() {
    let (mut world, _db, mut a_rx) = donation_world();
    give_item(&mut world, A, 9_000_002, LCOIN_ID, 99);
    drain(&mut a_rx);

    pledge_donation::handle_donation_request(&mut world, 1, &[1]);
    assert_eq!(world.clans[&CLAN].exp, 0);
    assert_eq!(var(&world, CLAN_DONATION_POINTS).as_deref(), Some("2"));
    let requests: Vec<_> = ex_of(&drain(&mut a_rx), opcodes::EX_PLEDGE_DONATION_REQUEST)
        .iter()
        .map(|p| request_line(p))
        .collect();
    assert_eq!(requests, vec![(1, 0, 2), (1, 1, 2)]);

    // Nothing stops a fourth donation; the points stay at 0.
    for _ in 0..3 {
        pledge_donation::handle_donation_request(&mut world, 1, &[1]);
    }
    assert_eq!(var(&world, CLAN_DONATION_POINTS).as_deref(), Some("0"));
}

/// L-Coins: as much clan exp as coins, and as many honor coins, with the
/// coin count sent.
#[test]
fn an_lcoin_donation_pays_honor_coins() {
    let (mut world, _db, mut a_rx) = donation_world();
    give_item(&mut world, A, 9_000_003, LCOIN_ID, 600);
    drain(&mut a_rx);

    pledge_donation::handle_donation_request(&mut world, 1, &[2]);
    assert_eq!(world.clans[&CLAN].exp, 500);
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, A, LCOIN_ID),
        100
    );
    let honor: i64 = var(&world, HONOR_COINS).unwrap().parse().unwrap();
    assert!(
        honor == 500 || honor == 1500,
        "500, plus 1000 on a critical"
    );
    assert!(drain(&mut a_rx).iter().any(|p| is_ex(p, 0x2B8)));
}

/// `criticalSuccess` under 5: 1000 more honor coins and five pouches mailed
/// to every member, offline ones too. Adena donations never roll it.
#[test]
fn a_critical_donation_mails_the_clan() {
    let (mut world, _db, _a) = donation_world();
    pledge_donation::critical_success(&mut world, A, CLAN, 2, 5);
    pledge_donation::critical_success(&mut world, A, CLAN, 0, 0);
    assert!(world.mail.messages.is_empty());

    pledge_donation::critical_success(&mut world, A, CLAN, 2, 4);
    assert_eq!(var(&world, HONOR_COINS).as_deref(), Some("1000"));
    let mut receivers: Vec<i32> = world
        .mail
        .messages
        .values()
        .inspect(|m| {
            assert_eq!(
                m.mail_type,
                crate::model::mail::MailType::PledgeDonationCriticalSuccess
            );
            assert!(m.subject.starts_with("Clan Rewards for "));
        })
        .map(|m| m.receiver_id)
        .collect();
    receivers.sort();
    assert_eq!(receivers, vec![A, B, OFFLINE]);
    let attached: Vec<i64> = world
        .mail
        .attachments
        .values()
        .flat_map(|inv| inv.items().iter().map(|i| i.count))
        .collect();
    assert_eq!(attached, vec![5; 3]);
}

/// The window's flag: a day since the board join, or not.
#[test]
fn the_donation_window_reads_the_join_time() {
    let (mut world, _db, mut a_rx) = donation_world();
    let flag = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        pledge_donation::handle_donation_info(world, 1);
        ex_of(&drain(rx), opcodes::EX_PLEDGE_DONATION_INFO)[0][7]
    };
    assert_eq!(flag(&mut world, &mut a_rx), 0, "never joined: accepted");
    pledge_donation::set_clan_join_time(&mut world, A, commons::util::now_millis());
    assert_eq!(flag(&mut world, &mut a_rx), 1, "joined today");
    assert!(var(&world, CLAN_JOIN_TIME).is_some());
}

/// The request lists only contributors, weekly then all-time; the daily
/// reset drops the weekly figures and the donation points.
#[test]
fn contributions_and_the_daily_reset() {
    let (mut world, mut db, mut a_rx) = donation_world();
    {
        let vars = &mut world.clans.get_mut(&CLAN).unwrap().vars;
        vars.set("CONTRIBUTION_3001", 70);
        vars.set("CONTRIBUTION_WEEKLY_3001", 20);
    }
    drain(&mut a_rx);
    pledge_donation::handle_contribution_list(&mut world, 1);
    let list = ex_of(&drain(&mut a_rx), opcodes::EX_PLEDGE_CONTRIBUTION_LIST)[0].clone();
    assert_eq!(int_at(&list, 3), 1);
    let name_len = i16::from_le_bytes([list[7], list[8]]) as usize;
    let at = 9 + name_len * 2;
    assert_eq!((int_at(&list, at), int_at(&list, at + 4)), (20, 70));

    crate::game_loop::helpers::set_player_var_int(&mut world, A, CLAN_DONATION_POINTS, 1);
    drain_db(&mut db);
    pledge_donation::reset_weekly_contributions(&mut world);
    pledge_donation::reset_donation_points(&mut world);
    let vars = &world.clans[&CLAN].vars;
    assert_eq!(
        (
            vars.get_int("CONTRIBUTION_3001"),
            vars.values.contains_key("CONTRIBUTION_WEEKLY_3001")
        ),
        (70, false)
    );
    assert!(vars.dirty);
    assert!(var(&world, CLAN_DONATION_POINTS).is_none());
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCharVarForAll { var } if var == CLAN_DONATION_POINTS
    )));
}
