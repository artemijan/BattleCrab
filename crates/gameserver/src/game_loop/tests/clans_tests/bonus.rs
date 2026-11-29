//! Essence's clan bonus: online minutes and the day's members-online count,
//! hunting points, the daily reset, the announcements and the claim.

use super::*;
use crate::data::clan_reward_data::ClanRewardData;
use crate::game_loop::clans::reward;
use crate::model::components::player::{CLAIMED_CLAN_REWARDS, PlayerVariables};

const CLAN: i32 = 77;
const A: i32 = 3001;
const B: i32 = 3002;
const OFFLINE: i32 = 3999;

fn bonus_world() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, db_rx, _l) = cast_test_world();
    world.data.clan_rewards = ClanRewardData::load_from(crate::data::DIST_GAME);
    world.cfg.character.alt_clan_members_time_for_bonus_ms = 60_000;
    let a = ingame_caster(&mut world, 1, A, 0, 0);
    let b = ingame_caster(&mut world, 2, B, 50, 0);
    install_clan(&mut world, CLAN, &[A, B]);
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .members
        .push(clan_member_p(OFFLINE));
    (world, db_rx, a, b)
}

fn var(world: &World, name: &str) -> i32 {
    world.clans[&CLAN].vars.get_int(name)
}

fn minute(world: &mut World) {
    advance_ticks(world, crate::scheduler::ms_to_ticks(60_000));
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<(i16, Vec<u8>)> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .map(|p| (i16::from_le_bytes([p[1], p[2]]), p[3..].to_vec()))
        .collect()
}

/// A member online adds a minute a minute; past `AltClanMembersTimeForBonus`
/// (strictly) they count toward `MAX_ONLINE_MEMBERS`, which only grows.
#[test]
fn online_minutes_raise_the_days_members_online() {
    let (mut world, _db, _a, _b) = bonus_world();
    reward::start_online_time_task(&mut world, A);
    reward::start_online_time_task(&mut world, B);

    minute(&mut world);
    let member = |w: &World, oid| w.clans[&CLAN].member(oid).unwrap().online_time_ms;
    assert_eq!((member(&world, A), member(&world, B)), (60_000, 60_000));
    assert_eq!(
        var(&world, "MAX_ONLINE_MEMBERS"),
        0,
        "60 s is not past 60 s"
    );

    minute(&mut world);
    assert_eq!(var(&world, "MAX_ONLINE_MEMBERS"), 2);

    // A relog retires the old task: still one minute a minute.
    reward::start_online_time_task(&mut world, A);
    minute(&mut world);
    assert_eq!(member(&world, A), 180_000);
}

/// At exactly 30 minutes the member's roster line goes out again, now with
/// the status 2 of a member past the bonus time.
#[test]
fn thirty_minutes_online_repaints_the_member() {
    let (mut world, _db, _a, mut b) = bonus_world();
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .members
        .iter_mut()
        .find(|m| m.char_id == A)
        .unwrap()
        .online_time_ms = 29 * 60_000;
    reward::start_online_time_task(&mut world, A);
    drain(&mut b);
    minute(&mut world);
    let update = drain(&mut b)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PLEDGE_SHOW_MEMBER_LIST_UPDATE)
        .expect("the roster line");
    assert_eq!(*update.last().unwrap(), 2);
}

/// The level reads yesterday's count: once it reaches a level the members
/// hear it, once.
#[test]
fn a_reached_login_level_is_announced_once() {
    let (mut world, _db, mut a, _b) = bonus_world();
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .vars
        .set("PREVIOUS_MAX_ONLINE_PLAYERS", 14);
    reward::start_online_time_task(&mut world, A);
    drain(&mut a);
    minute(&mut world);
    let sms = sm_ids_of(&drain(&mut a));
    assert!(sms.contains(&(
        server_packets::sm_ids::YOUR_CLAN_HAS_ACHIEVED_LOGIN_BONUS_LV_S1,
        vec![1, 20, 2]
    )));
    minute(&mut world);
    assert!(sm_ids_of(&drain(&mut a)).is_empty());
}

/// A kill's exp makes `(int) exp / 2960` hunting points.
#[test]
fn kills_add_hunting_points() {
    let (mut world, _db, _a, _b) = bonus_world();
    game_loop::death::add_hunting_points(&mut world, A, 2959.0, false);
    assert_eq!(var(&world, "HUNTING_POINTS"), 0);
    game_loop::death::add_hunting_points(&mut world, A, 6000.9, false);
    assert_eq!(var(&world, "HUNTING_POINTS"), 2);
    assert!(world.clans[&CLAN].vars.dirty);
}

/// The daily reset moves the day into `PREVIOUS_*`, clears hunting points,
/// online minutes and every member's claims (an offline one's in the DB),
/// stores the clan and tells the members. `MAX_ONLINE_MEMBERS` stays.
#[test]
fn the_daily_reset_moves_the_day_into_previous() {
    let (mut world, mut db, mut a, _b) = bonus_world();
    {
        let clan = world.clans.get_mut(&CLAN).unwrap();
        clan.vars.set("MAX_ONLINE_MEMBERS", 9);
        clan.vars.set("HUNTING_POINTS", 500);
        clan.members[0].online_time_ms = 120_000;
    }
    drain_db(&mut db);
    drain(&mut a);

    reward::reset_clan_bonus(&mut world);

    assert_eq!(var(&world, "PREVIOUS_MAX_ONLINE_PLAYERS"), 9);
    assert_eq!(var(&world, "PREVIOUS_HUNTING_POINTS"), 500);
    assert_eq!(var(&world, "MAX_ONLINE_MEMBERS"), 9);
    assert!(
        !world.clans[&CLAN]
            .vars
            .values
            .contains_key("HUNTING_POINTS")
    );
    assert_eq!(world.clans[&CLAN].members[0].online_time_ms, 0);
    let claimed = world
        .objects
        .get_component::<PlayerVariables>(&A)
        .unwrap()
        .get_int(CLAIMED_CLAN_REWARDS, -1);
    assert_eq!(claimed, 0);
    let cmds = drain_db(&mut db);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::StoreCharVar { char_id: OFFLINE, var, value }
            if var == CLAIMED_CLAN_REWARDS && value == "0"
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::StoreClanVariables { clan_id: CLAN, values } if values.len() == 3
    )));
    assert!(drain(&mut a).iter().any(|p| p[0] == 0xFE
        && i16::from_le_bytes([p[1], p[2]])
            == server_packets::opcodes::EX_PLEDGE_ACTIVITY_MARK_RESET));
}

fn claim_body(kind: u8) -> Vec<u8> {
    vec![kind]
}

/// A member claims each reached type once a day; before the first reset
/// writes the mask every type reads as claimed.
#[test]
fn a_reached_level_is_claimed_once() {
    let (mut world, _db, _a, _b) = bonus_world();
    let bonus = dist::skills().get(51021, 1).unwrap().clone();
    world.data.skill_data.insert_for_test(bonus);
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .vars
        .set("PREVIOUS_HUNTING_POINTS", 6_534_000);

    reward::handle_bonus_reward(&mut world, 1, &claim_body(1));
    assert!(!has_buff(&world, A, 51021), "unset mask: all claimed");

    reward::reset_clan_bonus(&mut world);
    world
        .clans
        .get_mut(&CLAN)
        .unwrap()
        .vars
        .set("PREVIOUS_HUNTING_POINTS", 6_534_000);
    reward::handle_bonus_reward(&mut world, 1, &claim_body(0));
    assert!(!has_buff(&world, A, 51016), "no members-online level");
    reward::handle_bonus_reward(&mut world, 1, &claim_body(2));
    reward::handle_bonus_reward(&mut world, 1, &claim_body(1));
    assert!(has_buff(&world, A, 51021), "hunting level 2's skill");
    let mask = |w: &World| {
        w.objects
            .get_component::<PlayerVariables>(&A)
            .unwrap()
            .get_int(CLAIMED_CLAN_REWARDS, -1)
    };
    assert_eq!(mask(&world), 2);
}

/// `ExPledgeBonusOpen`: top threshold, today's count, the top level's skill
/// id once a level is reached, the level, the claim flag; then the donation
/// info.
#[test]
fn the_bonus_window_shows_both_types() {
    let (mut world, _db, mut a, _b) = bonus_world();
    reward::reset_clan_bonus(&mut world);
    {
        let clan = world.clans.get_mut(&CLAN).unwrap();
        clan.vars.set("PREVIOUS_HUNTING_POINTS", 3_267_000);
        clan.vars.set("HUNTING_POINTS", 40);
        clan.vars.set("MAX_ONLINE_MEMBERS", 3);
    }
    drain(&mut a);
    reward::handle_bonus_open(&mut world, 1);
    let pkts = drain(&mut a);
    let open = pkts
        .iter()
        .find(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_PLEDGE_BONUS_UI_OPEN
        })
        .expect("ExPledgeBonusOpen");
    let int = |at: usize| i32::from_le_bytes(open[at..at + 4].try_into().unwrap());
    // Members online: 28 at the top, 3 today, no level.
    assert_eq!(
        (int(3), int(7), open[11], int(12), open[16], open[17]),
        (28, 3, 2, 0, 0, 0)
    );
    // Hunting: level 1 reached, shown with the top level's skill.
    assert_eq!(
        (int(18), int(22), open[26], int(27), open[31], open[32]),
        (13_068_000, 40, 2, 51023, 1, 1)
    );
    assert!(pkts.iter().any(|p| p[0] == 0xFE
        && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_PLEDGE_DONATION_INFO));
}
