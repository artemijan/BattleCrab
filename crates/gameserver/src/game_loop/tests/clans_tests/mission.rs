//! Salvation clan missions (pledge V2 ex 0x142 / 0x143).

use super::*;
use crate::data::daily_mission_data::{DailyMission, MissionHandler};
use crate::game_loop::clans::mission::{self, DAILY_MISSION_COUNT, DAILY_MISSION_ONE_TIME};
use crate::model::components::player::{DailyMissionEntries, MissionStatus, PlayerVariables};
use crate::network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;
const A: i32 = 3001;
const TOKEN: i32 = 45811;
/// The dist's missions start at 99; the test world's experience table stops
/// at 81, so these use 80.
const MISSION_LEVEL: i32 = 80;

fn level_mission(id: i32, min_level: i32, dual: bool) -> DailyMission {
    DailyMission {
        id,
        required_completions: min_level,
        rewards: vec![(-200, 300), (-300, 3000), (TOKEN, 1)],
        class_restriction: vec![],
        handler: MissionHandler::Level,
        min_level,
        max_level: 127,
        win_only: false,
        daily_reset: true,
        is_one_time: true,
        is_main_class_only: !dual,
        is_dual_class_only: dual,
        is_displayed_when_not_available: !dual,
    }
}

fn setup(level: i32) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let a = ingame_player(&mut world, 1, A, 0, 0, 0);
    install_clan(&mut world, CLAN, &[A]);
    world.clans.get_mut(&CLAN).unwrap().level = 5;
    world.objects.get_component_mut::<Player>(&A).unwrap().level = level;
    world.cfg.character.max_personal_fame_points = 100_000;
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::disabled();
    add_quest_items(&mut world, &[(TOKEN, "Clan Token", false)]);
    let d = &mut world.data.daily_missions;
    d.insert_for_test(level_mission(3001, MISSION_LEVEL, false));
    d.insert_for_test(level_mission(3013, MISSION_LEVEL, true));
    drain_db(&mut db_rx);
    (world, db_rx, a)
}

/// `(id, progress, status)` rows of the first `ExPledgeMissionInfo`.
fn info(pkts: &[Vec<u8>]) -> Option<Vec<(i32, i32, u8)>> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MISSION_INFO))?;
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let n = r.read_i32()?;
    Some(
        (0..n)
            .map(|_| {
                (
                    r.read_i32().unwrap(),
                    r.read_i32().unwrap(),
                    r.read_u8().unwrap(),
                )
            })
            .collect(),
    )
}

fn count(pkts: &[Vec<u8>]) -> Option<(i32, i32)> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MISSION_REWARD_COUNT))?;
    Some((
        i32::from_le_bytes(p[3..7].try_into().unwrap()),
        i32::from_le_bytes(p[7..11].try_into().unwrap()),
    ))
}

fn claim(world: &mut World, id: i32) {
    on_packet(
        world,
        1,
        ex_packet(exop::EX_PLEDGE_MISSION_REWARD, &id.to_le_bytes()),
    );
}

/// The window lists the main-class mission (the dual one stays hidden),
/// locked below its level; the count reads 0 of 16.
#[test]
fn info_lists_displayable_missions() {
    let (mut world, _db, mut a) = setup(79);
    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MISSION_INFO, &[]));
    let pkts = drain(&mut a);
    assert_eq!(info(&pkts), Some(vec![(3001, 80, 1)]));
    assert_eq!(count(&pkts), Some((0, 16)));
}

/// F14: below the mission level the claim pays nothing (Java paid every
/// level mission at any level).
#[test]
fn claim_below_the_level_pays_nothing() {
    let (mut world, _db, mut a) = setup(79);
    claim(&mut world, 3001);
    assert_eq!(world.clans[&CLAN].reputation_score, 0);
    assert_eq!(count_of_item(&world, A, TOKEN), 0);
    let vars = world.objects.get_component::<PlayerVariables>(&A).unwrap();
    assert!(vars.get_int_list(DAILY_MISSION_ONE_TIME).is_empty());
    let pkts = drain(&mut a);
    assert_eq!(info(&pkts), Some(vec![(3001, 80, 1)]));
}

/// Reaching the level makes the entry available (saved, row and count
/// sent). The claim then pays reputation, fame and the item once, records
/// the one-time list and completes the entry; a second claim pays nothing.
#[test]
fn level_up_then_claim_once() {
    let (mut world, mut db_rx, mut a) = setup(79);
    crate::game_loop::combat::death::add_level(&mut world, A, 79, 80);
    let pkts = drain(&mut a);
    assert_eq!(info(&pkts), Some(vec![(3001, 1, 3)]));
    assert_eq!(count(&pkts), Some((0, 16)));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreDailyMission {
            char_id: A,
            reward_id: 3001,
            status: 1,
            ..
        }
    )));

    claim(&mut world, 3001);
    assert_eq!(world.clans[&CLAN].reputation_score, 300);
    assert_eq!(
        world.objects.get_component::<Player>(&A).unwrap().fame,
        3000
    );
    assert_eq!(count_of_item(&world, A, TOKEN), 1);
    let pkts = drain(&mut a);
    for sm in [
        server_packets::sm_ids::YOU_EARNED_S1_CLAN_REPUTATION_POINTS_FOR_YOUR_CLAN,
        server_packets::sm_ids::YOU_ACQUIRED_S1_INDIVIDUAL_FAME,
    ] {
        assert!(has_system_message(&pkts, sm), "SM {sm}");
    }
    assert_eq!(info(&pkts), Some(vec![(3001, MISSION_LEVEL, 0)]));
    let vars = world.objects.get_component::<PlayerVariables>(&A).unwrap();
    assert_eq!(vars.get_int_list(DAILY_MISSION_ONE_TIME), vec![3001]);
    let e = world
        .objects
        .get_component::<DailyMissionEntries>(&A)
        .unwrap()
        .0[&3001];
    assert_eq!(e.status, MissionStatus::Completed);
    assert!(e.recently_completed);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreDailyMission {
            char_id: A,
            reward_id: 3001,
            status: 3,
            ..
        }
    )));

    // Still listed (recently completed), but claimed: nothing more.
    claim(&mut world, 3001);
    assert_eq!(world.clans[&CLAN].reputation_score, 300);
    assert_eq!(count_of_item(&world, A, TOKEN), 1);
}

/// Without a clan the window gets only the count, and a claim is ignored.
#[test]
fn clanless_player_gets_only_the_count() {
    let (mut world, _db, mut a) = setup(80);
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .clan_id = 0;
    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MISSION_INFO, &[]));
    let pkts = drain(&mut a);
    assert!(info(&pkts).is_none());
    assert_eq!(count(&pkts), Some((0, 16)));
    claim(&mut world, 3001);
    assert!(drain(&mut a).is_empty());
    assert_eq!(count_of_item(&world, A, TOKEN), 0);
}

/// Wednesday clears the weekly claim count, online and in the DB.
#[test]
fn weekly_reset_clears_the_count() {
    let (mut world, mut db_rx, _a) = setup(80);
    crate::game_loop::helpers::set_player_var_int(&mut world, A, DAILY_MISSION_COUNT, 4);
    mission::weekly_reset(&mut world);
    let vars = world.objects.get_component::<PlayerVariables>(&A).unwrap();
    assert_eq!(vars.get_int(DAILY_MISSION_COUNT, 0), 0);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(c,
        db::DbCommand::DeleteCharVarForAll { var } if var == DAILY_MISSION_COUNT)));
}
