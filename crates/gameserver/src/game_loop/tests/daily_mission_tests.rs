//! The Essence daily missions: the handlers' progress, claiming, the reset
//! and the mission level points they pay.

use super::*;
use crate::data::daily_mission_data::{
    DailyMission, DailyMissionData, MISSION_LEVEL_POINTS, MissionHandler,
};
use crate::data::mission_level::MissionLevelSeason;
use crate::game_loop::character::{daily_missions, mission_level};
use crate::model::components::player::{DailyMissions, MissionLevelProgress};
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
const MOB: i32 = 22_001;
const MOB_OID: i32 = 0x7200_0001;
const REWARD: i32 = 57;

fn mission(id: i32, handler: MissionHandler, required: i32, daily_reset: bool) -> DailyMission {
    DailyMission {
        id,
        rewards: vec![(REWARD, 10), (MISSION_LEVEL_POINTS, 30)],
        class_restriction: Vec::new(),
        required_completions: required,
        daily_reset,
        is_one_time: !daily_reset,
        main_class_only: true,
        dual_class_only: false,
        displayed_when_not_available: true,
        level_param: -1,
        handler: Some(handler),
    }
}

fn hunt() -> DailyMission {
    mission(
        2005,
        MissionHandler::Monster {
            min_level: 20,
            max_level: 75,
            ids: Vec::new(),
        },
        2,
        true,
    )
}

fn reach_20() -> DailyMission {
    mission(
        4001,
        MissionHandler::Level {
            min_level: 20,
            dual_class: false,
        },
        20,
        false,
    )
}

fn world(missions: Vec<DailyMission>) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    world.data.daily_missions = DailyMissionData::from_missions(missions);
    world.data.mission_level.set_for_test(
        202304,
        MissionLevelSeason {
            max_level: 3,
            bonus_level: 3,
            xp_for_level: [(1, 20), (2, 25), (3, 30)].into_iter().collect(),
            ..Default::default()
        },
    );
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level_class(&mut world, PLAYER, 30, 0);
    mission_level::on_enter_world(&mut world, PLAYER);
    add_test_npc(&mut world, MOB_OID, MOB, "Monster", 30, 100, 0, 0);
    (world, rx)
}

fn entry(world: &World, id: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<DailyMissions>(&PLAYER)
        .and_then(|d| d.0.get(&id))
        .map(|e| (e.status, e.progress))
}

fn claim(world: &mut World, id: i32) {
    // Past the reward lock and the action flood window.
    world.tick += 10;
    daily_missions::handle_one_day_reward_receive(world, 1, &(id as i16).to_le_bytes());
}

/// `ExOneDayReceiveRewardList`'s rows as `(id, status, progress)`.
fn listed(pkts: &[Vec<u8>]) -> Vec<(i32, i32, i32)> {
    let p = pkts
        .iter()
        .rev()
        .find(|p| is_ex(p, opcodes::EX_ONE_DAY_REWARD_LIST))
        .expect("the list");
    let count = i32::from_le_bytes(p[24..28].try_into().unwrap()) as usize;
    (0..count)
        .map(|i| {
            let at = 28 + i * 12;
            (
                i32::from(i16::from_le_bytes(p[at..at + 2].try_into().unwrap())),
                i32::from(p[at + 2]),
                i32::from_le_bytes(p[at + 4..at + 8].try_into().unwrap()),
            )
        })
        .collect()
}

fn gettable(pkts: &[Vec<u8>]) -> i32 {
    let p = pkts
        .iter()
        .rev()
        .find(|p| is_ex(p, opcodes::EX_ONE_DAY_REWARD_INFO))
        .expect("the count");
    i32::from_le_bytes(p[7..11].try_into().unwrap())
}

#[test]
fn kills_count_up_to_the_goal_and_the_claim_pays() {
    let (mut world, mut rx) = world(vec![hunt()]);
    daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    assert_eq!(
        entry(&world, 2005),
        Some((daily_missions::NOT_AVAILABLE, 1))
    );
    daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    assert_eq!(entry(&world, 2005), Some((daily_missions::AVAILABLE, 2)));
    // Past the goal nothing moves.
    daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    assert_eq!(entry(&world, 2005), Some((daily_missions::AVAILABLE, 2)));

    drain(&mut rx);
    claim(&mut world, 2005);
    let out = drain(&mut rx);
    assert_eq!(entry(&world, 2005).unwrap().0, daily_missions::COMPLETED);
    assert_eq!(inventory::count_of(&world, PLAYER, REWARD), 10);
    // 30 points: level 1 (20), then 10 of level 2's 25.
    let p = world
        .objects
        .get_component::<MissionLevelProgress>(&PLAYER)
        .unwrap();
    assert_eq!((p.level, p.exp), (1, 10));
    assert_eq!(listed(&out), vec![(2005, daily_missions::COMPLETED, 2)]);
    assert_eq!(gettable(&out), 0);

    // Claiming again pays nothing.
    claim(&mut world, 2005);
    assert_eq!(inventory::count_of(&world, PLAYER, REWARD), 10);
}

/// A monster more than 15 levels under the killer, or outside the
/// mission's band, does not count.
#[test]
fn kills_outside_the_level_band_do_not_count() {
    let (mut world, _rx) = world(vec![hunt()]);
    set_level_class(&mut world, PLAYER, 46, 0);
    daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    assert_eq!(entry(&world, 2005), None);
}

/// A partied kill counts for every member in range and no more than five
/// levels under the monster.
#[test]
fn a_party_kill_counts_for_members_in_range() {
    let (mut world, _rx) = world(vec![hunt()]);
    let _rx2 = ingame_player(&mut world, 2, PLAYER + 1, 100, 0, 0);
    set_level_class(&mut world, PLAYER + 1, 30, 0);
    let _rx3 = ingame_player(&mut world, 3, PLAYER + 2, 100, 0, 0);
    set_level_class(&mut world, PLAYER + 2, 24, 0);
    make_party(
        &mut world,
        &[PLAYER, PLAYER + 1, PLAYER + 2],
        LootRule::FindersKeepers,
    );
    daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    let progress = |oid: i32| {
        world
            .objects
            .get_component::<DailyMissions>(&oid)
            .and_then(|d| d.0.get(&2005))
            .map(|e| e.progress)
    };
    assert_eq!(progress(PLAYER), Some(1));
    assert_eq!(progress(PLAYER + 1), Some(1));
    assert_eq!(progress(PLAYER + 2), None);
}

/// The level handler opens at its level; the list reports the level as the
/// progress until it is available.
#[test]
fn reaching_the_level_opens_the_level_mission() {
    let (mut world, mut rx) = world(vec![reach_20()]);
    set_level_class(&mut world, PLAYER, 19, 0);
    drain(&mut rx);
    daily_missions::on_level_changed(&mut world, PLAYER);
    assert_eq!(entry(&world, 4001), None);
    assert_eq!(
        listed(&drain(&mut rx)),
        vec![(4001, daily_missions::NOT_AVAILABLE, 20)]
    );

    set_level_class(&mut world, PLAYER, 20, 0);
    daily_missions::on_level_changed(&mut world, PLAYER);
    let out = drain(&mut rx);
    assert_eq!(entry(&world, 4001), Some((daily_missions::AVAILABLE, 0)));
    assert_eq!(gettable(&out), 1);
    assert_eq!(listed(&out), vec![(4001, daily_missions::AVAILABLE, 0)]);

    // One-time: shown while recently completed, gone after a relog's
    // cache loss (the reset never clears a non-daily mission).
    claim(&mut world, 4001);
    assert_eq!(
        listed(&drain(&mut rx)),
        vec![(4001, daily_missions::COMPLETED, 20)]
    );
    daily_missions::reset(&mut world);
    assert!(world.daily_mission_recent.contains(&(PLAYER, 4001)));
    world.daily_mission_recent.clear();
    daily_missions::on_level_changed(&mut world, PLAYER);
    assert!(listed(&drain(&mut rx)).is_empty());
}

/// Java's `isAvailable` promotes a finished entry but answers `false` that
/// time: the first claim only opens it.
#[test]
fn a_finished_entry_needs_a_second_claim() {
    let (mut world, _rx) = world(vec![hunt()]);
    world.objects.add_components(
        &PLAYER,
        DailyMissions(
            [(
                2005,
                crate::db::DailyMissionRow {
                    reward_id: 2005,
                    status: daily_missions::NOT_AVAILABLE,
                    progress: 5,
                    last_completed: 0,
                },
            )]
            .into_iter()
            .collect(),
        ),
    );
    claim(&mut world, 2005);
    assert_eq!(entry(&world, 2005), Some((daily_missions::AVAILABLE, 5)));
    assert_eq!(inventory::count_of(&world, PLAYER, REWARD), 0);
    claim(&mut world, 2005);
    assert_eq!(inventory::count_of(&world, PLAYER, REWARD), 10);
}

/// The reset drops completed entries of daily missions only; progress on an
/// unfinished one carries over.
#[test]
fn the_daily_reset_clears_completed_daily_entries() {
    let mut other = hunt();
    other.id = 2006;
    let (mut world, _rx) = world(vec![hunt(), other]);
    for _ in 0..2 {
        daily_missions::on_kill(&mut world, PLAYER, MOB_OID, MOB);
    }
    claim(&mut world, 2005);
    world
        .objects
        .get_component_mut::<DailyMissions>(&PLAYER)
        .unwrap()
        .0
        .get_mut(&2006)
        .unwrap()
        .progress = 1;
    world
        .objects
        .get_component_mut::<DailyMissions>(&PLAYER)
        .unwrap()
        .0
        .get_mut(&2006)
        .unwrap()
        .status = daily_missions::NOT_AVAILABLE;
    daily_missions::reset(&mut world);
    assert_eq!(entry(&world, 2005), None);
    assert_eq!(
        entry(&world, 2006),
        Some((daily_missions::NOT_AVAILABLE, 1))
    );
    assert!(world.daily_mission_recent.is_empty());
}

/// A second clan join marks the mission completed without paying.
#[test]
fn joining_a_clan_twice_completes_the_mission() {
    let (mut world, _rx) = world(vec![mission(3001, MissionHandler::JoinClan, 1, false)]);
    daily_missions::on_clan_join(&mut world, PLAYER);
    assert_eq!(entry(&world, 3001), Some((daily_missions::AVAILABLE, 1)));
    daily_missions::on_clan_join(&mut world, PLAYER);
    assert_eq!(entry(&world, 3001), Some((daily_missions::COMPLETED, 1)));
}

/// `loginweekend`: Saturday to Monday, before 06:00 and in an hour's first
/// half.
#[test]
fn the_weekend_login_window_reads_as_java_does() {
    let mut gd = crate::data::GameData::for_test();
    gd.daily_missions = DailyMissionData::from_missions(vec![mission(
        1017,
        MissionHandler::LoginWeekend,
        1,
        false,
    )]);
    // 2026-11-07 is a Saturday.
    let saturday = commons::util::days_from_civil(2026, 11, 7) * 86_400_000;
    let at = |h: i64, m: i64| saturday + (h * 60 + m) * 60_000;
    for (now, open) in [(at(5, 10), true), (at(5, 40), false), (at(7, 0), false)] {
        let mut entries = DailyMissions::default();
        daily_missions::on_login(&gd, &mut entries, now);
        assert_eq!(
            entries.0[&1017].status == daily_missions::AVAILABLE,
            open,
            "{now}"
        );
    }
}

#[test]
fn mission_points_stop_at_the_season_cap() {
    let (mut world, _rx) = world(Vec::new());
    mission_level::add_exp(&mut world, PLAYER, 1000);
    let p = world
        .objects
        .get_component::<MissionLevelProgress>(&PLAYER)
        .unwrap()
        .clone();
    assert_eq!((p.level, p.exp), (3, 0));
    mission_level::store(&mut world, PLAYER);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, PLAYER, "MISSION_LEVEL_PROGRESS_202304"),
        Some(
            "CurrentLevel:3;LevelXP:0;ListOfNormalRewards:;ListOfKeyRewards:;SpecialReward:false;BonusReward:false;ListOfBonusRewards:;"
        )
    );
}
