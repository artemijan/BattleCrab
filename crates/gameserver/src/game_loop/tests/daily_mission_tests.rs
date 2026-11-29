//! The Essence daily missions: the handlers' progress, claiming, the reset
//! and the mission level points they pay.

use super::*;
use crate::data::daily_mission_data::{
    DailyMission, DailyMissionData, MISSION_LEVEL_POINTS, MissionHandler,
};
use crate::data::mission_level::MissionLevelSeason;
use crate::game_loop::character::{daily_missions, mission_level};
use crate::model::components::player::{DailyMissions, MissionLevelProgress};
use crate::network::server_packets::{opcodes, sm_ids};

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

/// The real 202304 season, the player at `level`.
fn season_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = world(Vec::new());
    world.data.mission_level =
        crate::data::mission_level::MissionLevelData::load_from(crate::data::DIST_GAME);
    world
        .objects
        .get_component_mut::<MissionLevelProgress>(&PLAYER)
        .unwrap()
        .level = level;
    for item_id in [3031, 90907, 94271, 94269, 91712, 92035, 97357, 91641] {
        world
            .data
            .item_data
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                kind: crate::data::item_data::kinds::ItemKind::Etc,
                is_stackable: true,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
    (world, rx)
}

/// `ExMissionLevelRewardList`: rows, then level, percent, year, month,
/// available, extra.
fn level_list(pkts: &[Vec<u8>]) -> (Vec<(i32, i32, i32)>, [i32; 6]) {
    let p = pkts
        .iter()
        .rev()
        .find(|p| is_ex(p, opcodes::EX_MISSION_LEVEL_REWARD_LIST))
        .expect("the mission level list");
    let int = |at: usize| i32::from_le_bytes(p[3 + at..7 + at].try_into().unwrap());
    let n = int(0) as usize;
    let rows = (0..n)
        .map(|i| (int(4 + i * 12), int(8 + i * 12), int(12 + i * 12)))
        .collect();
    let tail = 4 + n * 12;
    (rows, std::array::from_fn(|i| int(tail + i * 4)))
}

fn receive(world: &mut World, level: i32, kind: i32) {
    world.tick += 10;
    let mut body = level.to_le_bytes().to_vec();
    body.extend(kind.to_le_bytes());
    mission_level::handle_receive_reward(world, 1, &body);
}

#[test]
fn a_fresh_season_shows_the_placeholder_row() {
    let (mut world, mut rx) = season_world(0);
    drain(&mut rx);
    mission_level::handle_reward_list(&mut world, 1);
    let (rows, tail) = level_list(&drain(&mut rx));
    assert_eq!(rows, vec![(3, -1, 0)]);
    assert_eq!(tail, [0, 0, 2023, 4, 0, 0]);
}

/// Normal rows, then the key rows in Java's `HashMap` order; level 1's
/// normal reward is taken once and only once.
#[test]
fn the_reward_list_and_a_normal_claim() {
    let (mut world, mut rx) = season_world(8);
    world
        .objects
        .get_component_mut::<MissionLevelProgress>(&PLAYER)
        .unwrap()
        .exp = 22;
    drain(&mut rx);
    receive(&mut world, 1, 1);
    let (rows, tail) = level_list(&drain(&mut rx));
    assert_eq!(
        rows,
        vec![
            (1, 1, 2),
            (1, 2, 1),
            (1, 3, 1),
            (1, 4, 1),
            (1, 5, 1),
            (1, 6, 1),
            (1, 7, 1),
            (1, 8, 1),
            (2, 4, 1),
            (2, 8, 1),
        ]
    );
    // Level 8, 22 of level 8's 55, nine open.
    assert_eq!(tail, [8, 40, 2023, 4, 9, 0]);
    assert_eq!(inventory::count_of(&world, PLAYER, 3031), 100);

    receive(&mut world, 1, 1);
    assert!(drain(&mut rx).is_empty(), "taken: no answer");
    // A key level not yet reached.
    receive(&mut world, 12, 2);
    assert!(drain(&mut rx).is_empty());
}

/// At the cap: the special reward, then a bonus per level from the bonus
/// level on.
#[test]
fn the_special_then_the_bonus_at_the_cap() {
    let (mut world, mut rx) = season_world(30);
    receive(&mut world, 30, 4);
    assert!(
        drain(&mut rx).is_empty(),
        "the bonus needs the special first"
    );
    receive(&mut world, 30, 3);
    assert_eq!(inventory::count_of(&world, PLAYER, 97357), 1);
    drain(&mut rx);
    receive(&mut world, 30, 4);
    let (rows, tail) = level_list(&drain(&mut rx));
    assert_eq!(inventory::count_of(&world, PLAYER, 91641), 20);
    assert_eq!(rows.last(), Some(&(3, 30, 2)));
    // The key rows walk Java's `HashMap` buckets.
    let keys: Vec<i32> = rows.iter().filter(|r| r.0 == 2).map(|r| r.1).collect();
    assert_eq!(keys, vec![16, 4, 20, 8, 24, 12, 28]);
    assert_eq!(tail[5], 0, "no bonus level left");
    let p = world
        .objects
        .get_component::<MissionLevelProgress>(&PLAYER)
        .unwrap();
    assert_eq!(p.bonus_rewards, vec![30]);
    assert!(!p.bonus_reward);
}

#[test]
fn the_level_jump_costs_1000_l_coins() {
    let (mut world, mut rx) = season_world(3);
    drain(&mut rx);
    world.tick += 10;
    mission_level::handle_jump_level(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN
    ));
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id: crate::data::item_data::LCOIN_ID,
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            is_stackable: true,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
    inventory::add_inventory_item_tracked(
        &mut world,
        PLAYER,
        crate::data::item_data::LCOIN_ID,
        1000,
    );
    world.tick += 10;
    mission_level::handle_jump_level(&mut world, 1);
    assert_eq!(
        world
            .objects
            .get_component::<MissionLevelProgress>(&PLAYER)
            .unwrap()
            .level,
        30
    );
    assert_eq!(
        inventory::count_of(&world, PLAYER, crate::data::item_data::LCOIN_ID),
        0
    );
}

/// `boss`: a raid boss in an instance counts for every party member in
/// range, whatever their level; one outside an instance does not count.
#[test]
fn an_instanced_raid_kill_counts_for_the_party_in_range() {
    let boss = mission(2101, MissionHandler::Boss, 1, true);
    let (mut world, _rx) = world(vec![boss]);
    const RAID: i32 = 22_002;
    const RAID_OID: i32 = 0x7200_0002;
    add_test_npc(&mut world, RAID_OID, RAID, "RaidBoss", 80, 100, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, PLAYER + 1, 100, 0, 0);
    set_level_class(&mut world, PLAYER + 1, 1, 0);
    let _rx3 = ingame_player(&mut world, 3, PLAYER + 2, 9000, 0, 0);
    make_party(
        &mut world,
        &[PLAYER, PLAYER + 1, PLAYER + 2],
        LootRule::FindersKeepers,
    );
    let progress = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<DailyMissions>(&oid)
            .and_then(|d| d.0.get(&2101))
            .map(|e| (e.status, e.progress))
    };
    daily_missions::on_kill(&mut world, PLAYER, RAID_OID, RAID);
    assert_eq!(progress(&world, PLAYER), None, "not in an instance");
    world
        .objects
        .add_components(&RAID_OID, crate::model::components::space::InstanceId(7));
    daily_missions::on_kill(&mut world, PLAYER, RAID_OID, RAID);
    assert_eq!(
        progress(&world, PLAYER),
        Some((daily_missions::AVAILABLE, 1))
    );
    assert_eq!(
        progress(&world, PLAYER + 1),
        Some((daily_missions::AVAILABLE, 1))
    );
    assert_eq!(progress(&world, PLAYER + 2), None, "out of range");
    // A common monster in the instance is no boss.
    let (mut world2, _rx) = self::world(vec![mission(2101, MissionHandler::Boss, 1, true)]);
    world2
        .objects
        .add_components(&MOB_OID, crate::model::components::space::InstanceId(7));
    daily_missions::on_kill(&mut world2, PLAYER, MOB_OID, MOB);
    assert_eq!(progress(&world2, PLAYER), None);
}

/// `fishing` and `purge`: each counts within the level window; fishing only
/// on a win.
#[test]
fn fishing_and_purge_rewards_count_in_the_level_window() {
    let fish = mission(
        2102,
        MissionHandler::Fishing {
            min_level: 20,
            max_level: 40,
        },
        2,
        true,
    );
    let purge = mission(
        2103,
        MissionHandler::Purge {
            min_level: 31,
            max_level: i32::MAX,
        },
        1,
        true,
    );
    let (mut world, _rx) = world(vec![fish, purge]);
    daily_missions::on_fishing(&mut world, PLAYER, false);
    assert_eq!(entry(&world, 2102), None, "a lost fish");
    daily_missions::on_fishing(&mut world, PLAYER, true);
    daily_missions::on_fishing(&mut world, PLAYER, true);
    assert_eq!(entry(&world, 2102), Some((daily_missions::AVAILABLE, 2)));
    // Level 30 is under the purge window.
    daily_missions::on_purge_reward(&mut world, PLAYER);
    assert_eq!(entry(&world, 2103), None);
    set_level_class(&mut world, PLAYER, 31, 0);
    daily_missions::on_purge_reward(&mut world, PLAYER);
    assert_eq!(entry(&world, 2103), Some((daily_missions::AVAILABLE, 1)));
}

/// `quest`: only a `DAILY` exit counts.
#[test]
fn only_a_daily_quest_exit_counts() {
    let (mut world, _rx) = world(vec![mission(2104, MissionHandler::Quest, 1, true)]);
    use crate::game_loop::quests::QuestType;
    daily_missions::on_quest_complete(&mut world, PLAYER, QuestType::OneTime);
    daily_missions::on_quest_complete(&mut world, PLAYER, QuestType::Repeatable);
    assert_eq!(entry(&world, 2104), None);
    daily_missions::on_quest_complete(&mut world, PLAYER, QuestType::Daily);
    assert_eq!(entry(&world, 2104), Some((daily_missions::AVAILABLE, 1)));
}

/// `siege`: a starting siege opens the mission outright for the online
/// members of its clans in the level window, a completed entry included,
/// and its `isAvailable` never promotes on progress.
#[test]
fn a_starting_siege_opens_the_mission_for_its_clans() {
    let siege = mission(
        2105,
        MissionHandler::Siege {
            min_level: 0,
            max_level: i32::MAX,
        },
        1,
        true,
    );
    let (mut world, mut rx) = world(vec![siege]);
    let mut clan = test_clan(77, PLAYER);
    clan.members.push(clan_member(PLAYER, "P"));
    world.clans.insert(77, clan);
    daily_missions::on_castle_siege_start(&mut world, &[78]);
    assert_eq!(entry(&world, 2105), None);
    daily_missions::on_castle_siege_start(&mut world, &[77]);
    assert_eq!(entry(&world, 2105), Some((daily_missions::AVAILABLE, 0)));
    claim(&mut world, 2105);
    drain(&mut rx);
    assert_eq!(
        entry(&world, 2105).map(|e| e.0),
        Some(daily_missions::COMPLETED)
    );
    daily_missions::on_castle_siege_start(&mut world, &[77]);
    assert_eq!(
        entry(&world, 2105).map(|e| e.0),
        Some(daily_missions::AVAILABLE)
    );
}
