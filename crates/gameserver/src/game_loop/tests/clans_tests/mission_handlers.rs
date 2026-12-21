//! The nine non-level clan mission handlers (R10): each fed from its event,
//! then claimed through `RequestExPledgeMissionReward`.

use super::*;
use crate::data::daily_mission_data::{DailyMission, MissionHandler};
use crate::game_loop::clans::mission::{self, DAILY_MISSION_COUNT};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::components::player::{
    DailyMissionEntries, MissionEntry, MissionStatus, PlayerVariables,
};
use crate::model::components::social::Quests;
use crate::model::components::space::InstanceId;
use crate::model::siege::{Siege, SiegeClan, SiegeClanType};
use crate::network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;
const A: i32 = 3001;
const B: i32 = 3002;
const TOKEN: i32 = 45811;

fn mission(id: i32, handler: MissionHandler, required: i32, one_time: bool) -> DailyMission {
    DailyMission {
        id,
        required_completions: required,
        rewards: vec![(TOKEN, 1)],
        class_restriction: vec![],
        handler,
        min_level: 0,
        max_level: 127,
        win_only: false,
        daily_reset: true,
        is_one_time: one_time,
        is_main_class_only: true,
        is_dual_class_only: false,
        is_displayed_when_not_available: true,
    }
}

/// A and B, both level 40, in one clan; the missions given are the only ones.
fn setup(
    missions: Vec<DailyMission>,
) -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    let a = ingame_player(&mut world, 1, A, 0, 0, 0);
    let b = ingame_player(&mut world, 2, B, 0, 0, 0);
    install_clan(&mut world, CLAN, &[A, B]);
    for oid in [A, B] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .level = 40;
    }
    world.cfg.flood_protector = crate::config::FloodProtectorsConfig::disabled();
    add_quest_items(&mut world, &[(TOKEN, "Clan Token", false)]);
    for m in missions {
        world.data.daily_missions.insert_for_test(m);
    }
    drain_db(&mut db_rx);
    (world, db_rx, a, b)
}

fn entry(world: &World, oid: i32, id: i32) -> Option<MissionEntry> {
    world
        .objects
        .get_component::<DailyMissionEntries>(&oid)
        .and_then(|e| e.0.get(&id).copied())
}

fn status(world: &World, oid: i32, id: i32) -> Option<MissionStatus> {
    entry(world, oid, id).map(|e| e.status)
}

fn claim(world: &mut World, client_id: u32, id: i32) {
    on_packet(
        world,
        client_id,
        ex_packet(exop::EX_PLEDGE_MISSION_REWARD, &id.to_le_bytes()),
    );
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

/// A script with nothing in it, to own a `QuestState`.
struct Daily;

impl QuestScript for Daily {
    fn id(&self) -> i32 {
        9_999
    }
    fn name(&self) -> &'static str {
        "Q09999_TestDaily"
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
}

/// Finish the test quest as `kind`.
fn finish_quest(world: &mut World, kind: QuestType) {
    let mut ctx = QuestCtx::new_for_test(world, 1, A, std::sync::Arc::new(Daily));
    ctx.start_quest();
    ctx.exit_quest_type(kind, true);
}

/// Two daily quests make a repeatable quest mission claimable: the window
/// shows the count, the claim pays, adds to the weekly count and starts the
/// entry over. A one-time or repeatable exit doesn't count.
#[test]
fn daily_quests_count_and_a_repeatable_claim_starts_over() {
    let (mut world, mut db_rx, mut a, _b) =
        setup(vec![mission(7001, MissionHandler::Quest, 2, false)]);
    finish_quest(&mut world, QuestType::OneTime);
    finish_quest(&mut world, QuestType::Repeatable);
    assert_eq!(entry(&world, A, 7001), None);

    finish_quest(&mut world, QuestType::Daily);
    let e = entry(&world, A, 7001).unwrap();
    assert_eq!((e.status, e.progress), (MissionStatus::NotAvailable, 1));
    finish_quest(&mut world, QuestType::Daily);
    assert_eq!(status(&world, A, 7001), Some(MissionStatus::Available));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreDailyMission {
            char_id: A,
            reward_id: 7001,
            status: 1,
            progress: 2,
            ..
        }
    )));
    drain(&mut a);
    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_MISSION_INFO, &[]));
    assert_eq!(info(&drain(&mut a)), Some(vec![(7001, 2, 3)]));

    claim(&mut world, 1, 7001);
    assert_eq!(count_of_item(&world, A, TOKEN), 1);
    let e = entry(&world, A, 7001).unwrap();
    assert_eq!((e.status, e.progress), (MissionStatus::NotAvailable, 0));
    let vars = world.objects.get_component::<PlayerVariables>(&A).unwrap();
    assert_eq!(vars.get_int(DAILY_MISSION_COUNT, 0), 1);
    claim(&mut world, 1, 7001);
    assert_eq!(count_of_item(&world, A, TOKEN), 1);
}

/// `exitQuest(DAILY)` completes the quest and stamps the next 06:30.
#[test]
fn a_daily_exit_completes_and_sets_the_restart_time() {
    let (mut world, _db, _a, _b) = setup(vec![]);
    finish_quest(&mut world, QuestType::Daily);
    let quests = world.objects.get_component::<Quests>(&A).unwrap();
    let qs = &quests.0["Q09999_TestDaily"];
    assert!(qs.is_completed());
    let restart: i64 = qs.vars[crate::model::quest::RESTART_VAR].parse().unwrap();
    let now = commons::util::now_millis();
    assert!(restart > now && restart <= now + 86_400_000);
    assert_eq!(restart.rem_euclid(86_400_000), 390 * 60_000);
    assert!(!qs.is_now_available(now));
    assert!(qs.is_now_available(restart));
}

/// F117: an entry whose count reached the mark without being opened pays on
/// the first claim (Java opened it and refused that claim).
#[test]
fn a_finished_count_pays_on_the_first_claim() {
    let (mut world, _db, _a, _b) = setup(vec![mission(7002, MissionHandler::Fishing, 3, true)]);
    world
        .objects
        .get_component_mut::<DailyMissionEntries>(&A)
        .unwrap()
        .0
        .insert(
            7002,
            MissionEntry {
                progress: 3,
                ..Default::default()
            },
        );
    claim(&mut world, 1, 7002);
    assert_eq!(count_of_item(&world, A, TOKEN), 1);
    assert_eq!(status(&world, A, 7002), Some(MissionStatus::Completed));
}

/// A raid boss killed in an instance counts for the party members near it;
/// one killed in the open world counts for nobody.
#[test]
fn an_instanced_raid_kill_counts_for_the_party_in_range() {
    let (mut world, _db, _a, _b) = setup(vec![mission(7003, MissionHandler::Boss, 1, true)]);
    make_party(&mut world, &[A, B], LootRule::FindersKeepers);
    world.objects.get_component_mut::<Position>(&B).unwrap().x = 50_000;

    add_test_npc(&mut world, NPC_OID, 29_001, "RaidBoss", 40, 0, 0, 0);
    crate::game_loop::npc::npc_do_die(&mut world, NPC_OID, A);
    assert_eq!(entry(&world, A, 7003), None, "open world");

    add_test_npc(&mut world, NPC_OID + 1, 29_001, "RaidBoss", 40, 0, 0, 0);
    world.objects.add_components(&(NPC_OID + 1), InstanceId(7));
    crate::game_loop::npc::npc_do_die(&mut world, NPC_OID + 1, A);
    assert_eq!(status(&world, A, 7003), Some(MissionStatus::Available));
    assert_eq!(entry(&world, B, 7003), None, "out of range");
}

/// A plain monster in an instance doesn't count.
#[test]
fn an_instanced_monster_kill_does_not_count() {
    let (mut world, _db, _a, _b) = setup(vec![mission(7003, MissionHandler::Boss, 1, true)]);
    add_test_npc(&mut world, NPC_OID, 20_001, "Monster", 40, 0, 0, 0);
    world.objects.add_components(&NPC_OID, InstanceId(7));
    crate::game_loop::npc::npc_do_die(&mut world, NPC_OID, A);
    assert_eq!(entry(&world, A, 7003), None);
}

/// Fishing counts a landed fish inside the level window only.
#[test]
fn fishing_counts_wins_within_the_level_window() {
    let mut m = mission(7004, MissionHandler::Fishing, 2, true);
    m.min_level = 30;
    m.max_level = 39;
    let (mut world, _db, _a, _b) = setup(vec![m]);
    mission::on_fishing(&mut world, A, true);
    assert_eq!(entry(&world, A, 7004), None, "level 40 is above the window");
    world.objects.get_component_mut::<Player>(&A).unwrap().level = 35;
    mission::on_fishing(&mut world, A, false);
    assert_eq!(entry(&world, A, 7004), None, "a lost fish");
    mission::on_fishing(&mut world, A, true);
    mission::on_fishing(&mut world, A, true);
    let e = entry(&world, A, 7004).unwrap();
    assert_eq!((e.status, e.progress), (MissionStatus::Available, 2));
}

/// Olympiad: both sides count, or the winner alone with `winOnly`.
#[test]
fn olympiad_counts_both_sides_unless_win_only() {
    let mut win_only = mission(7006, MissionHandler::Olympiad, 1, true);
    win_only.win_only = true;
    let (mut world, _db, _a, _b) = setup(vec![
        mission(7005, MissionHandler::Olympiad, 1, true),
        win_only,
    ]);
    mission::on_olympiad_result(&mut world, Some(A), Some(B));
    assert_eq!(status(&world, A, 7005), Some(MissionStatus::Available));
    assert_eq!(status(&world, B, 7005), Some(MissionStatus::Available));
    assert_eq!(status(&world, A, 7006), Some(MissionStatus::Available));
    assert_eq!(entry(&world, B, 7006), None);
}

/// A siege start opens the mission for the online members of its attacker
/// and owner clans, within the level window, even a completed entry. A clan
/// still waiting for approval as a defender gets nothing.
#[test]
fn a_siege_start_opens_it_for_the_clans_online_members() {
    const OTHER: i32 = 5001;
    const C: i32 = 3003;
    let mut m = mission(7007, MissionHandler::Siege, 1, false);
    m.max_level = 50;
    let (mut world, _db, _a, _b) = setup(vec![m]);
    let _c = ingame_player(&mut world, 3, C, 0, 0, 0);
    install_clan(&mut world, OTHER, &[C]);
    world.objects.get_component_mut::<Player>(&B).unwrap().level = 60;
    world
        .objects
        .get_component_mut::<DailyMissionEntries>(&A)
        .unwrap()
        .0
        .insert(
            7007,
            MissionEntry {
                status: MissionStatus::Completed,
                ..Default::default()
            },
        );
    let mut siege = Siege::new(3);
    siege.clans.push(SiegeClan {
        clan_id: CLAN,
        kind: SiegeClanType::Attacker,
    });
    siege.clans.push(SiegeClan {
        clan_id: OTHER,
        kind: SiegeClanType::DefenderPending,
    });
    world.sieges.insert(3, siege);
    mission::on_siege_start(&mut world, 3);
    assert_eq!(status(&world, A, 7007), Some(MissionStatus::Available));
    assert_eq!(entry(&world, B, 7007), None, "above the window");
    assert_eq!(entry(&world, C, 7007), None, "pending defender");

    world.sieges.get_mut(&3).unwrap().clans[1].kind = SiegeClanType::Owner;
    mission::on_siege_start(&mut world, 3);
    assert_eq!(status(&world, C, 7007), Some(MissionStatus::Available));
}

/// Founding a clan opens the join-clan mission. F119: a later join before
/// the claim leaves it open (Java completed it, losing the reward).
#[test]
fn founding_a_clan_opens_join_clan_and_a_rejoin_keeps_it() {
    const C: i32 = 3003;
    let (mut world, _db, _a, _b) = setup(vec![mission(7008, MissionHandler::JoinClan, 1, true)]);
    let mut c = ingame_player(&mut world, 3, C, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&C).unwrap().level = 40;
    let clan = crate::game_loop::clans::create_clan(&mut world, C, "Founders");
    assert!(clan.is_some());
    let e = entry(&world, C, 7008).unwrap();
    assert_eq!((e.status, e.progress), (MissionStatus::Available, 1));

    mission::on_clan_join(&mut world, C);
    assert_eq!(status(&world, C, 7008), Some(MissionStatus::Available));
    drain(&mut c);
    claim(&mut world, 3, 7008);
    assert_eq!(count_of_item(&world, C, TOKEN), 1);
    assert_eq!(status(&world, C, 7008), Some(MissionStatus::Completed));
}

/// Joining a clan sends the mission count and window, as
/// `Clan.addClanMember` does, and opens the join-clan mission.
#[test]
fn joining_a_clan_sends_the_mission_window() {
    const C: i32 = 3003;
    let (mut world, _db, _a, _b) = setup(vec![mission(7008, MissionHandler::JoinClan, 1, true)]);
    let mut c = ingame_player(&mut world, 3, C, 0, 0, 0);
    drain(&mut c);
    crate::game_loop::clans::add_clan_member(&mut world, CLAN, C, 0);
    let pkts = drain(&mut c);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MISSION_REWARD_COUNT))
    );
    assert_eq!(info(&pkts), Some(vec![(7008, 0, 2)]));
    assert_eq!(status(&world, C, 7008), Some(MissionStatus::Available));
}

/// Every login opens the month mission unless it was completed.
#[test]
fn a_login_opens_the_month_mission_unless_completed() {
    let (mut world, mut db_rx, _a, _b) =
        setup(vec![mission(7009, MissionHandler::LoginMonth, 1, true)]);
    world
        .objects
        .get_component_mut::<DailyMissionEntries>(&B)
        .unwrap()
        .0
        .insert(
            7009,
            MissionEntry {
                status: MissionStatus::Completed,
                ..Default::default()
            },
        );
    mission::on_login(&mut world, A);
    mission::on_login(&mut world, B);
    let e = entry(&world, A, 7009).unwrap();
    assert_eq!((e.status, e.progress), (MissionStatus::Available, 1));
    assert_eq!(status(&world, B, 7009), Some(MissionStatus::Completed));
    let stored = drain_db(&mut db_rx)
        .into_iter()
        .filter(|c| matches!(c, db::DbCommand::StoreDailyMission { .. }))
        .count();
    assert_eq!(stored, 2, "Java stores the entry either way");
}
