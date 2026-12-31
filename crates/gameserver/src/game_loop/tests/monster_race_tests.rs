use super::*;
use crate::game_loop::character::inventory;
use commons::number::ToNumber;

use rustc_hash::FxHashMap;

use crate::game_loop::activities::monster_race::{self, calculate_odds, roll_speeds};
use crate::game_loop::scheduler::ScheduledTask;
use data::model::monster_race::RaceState;
use network::server_packets;

#[test]
fn roll_speeds_picks_the_fastest_lane_as_the_winner() {
    let (world, ..) = test_world();
    let (speeds, first, second) = roll_speeds(&world);

    let totals: Vec<(i32, i32)> = (0..8)
        .map(|i| (i.to_i32() + 1, speeds[i].iter().sum()))
        .collect();
    let max = totals.iter().map(|&(_, t)| t).max().unwrap();
    assert_eq!(first.1, max, "first place has the highest total speed");
    assert!(totals.iter().any(|&(lane, t)| lane == first.0 && t == max));
    assert!(first.1 >= second.1, "first outranks second");
    assert!((1..=8).contains(&first.0) && (1..=8).contains(&second.0));
    for lane in &speeds {
        assert_eq!(lane[19], 100);
        assert!(lane[..19].iter().all(|&s| (65..=124).contains(&s)));
    }
}

#[test]
fn calculate_odds_is_pari_mutuel() {
    let mut bets = FxHashMap::default();
    bets.insert(1, 100);
    bets.insert(2, 300);
    // Pool = 400. lane1 = 400*0.7/100 = 2.8; lane2 = 0.93 → floored to 1.25.
    let odds = calculate_odds(&bets);
    assert_eq!(odds.len(), 8);
    assert!((odds[0] - 2.8).abs() < 1e-9);
    assert!((odds[1] - 1.25).abs() < 1e-9);
    assert_eq!(odds[2], 0.0);
}

/// The speed steps are sent only while the race is being set up (`code1 == 0`).
#[test]
fn mon_race_info_writes_each_lane_in_javas_order() {
    use commons::network::PacketReader;
    let monsters: [(i32, i32, f64, f64); 8] =
        std::array::from_fn(|i| (1000 + i.to_i32(), 30 + i.to_i32(), 8.0 + i.to_f64(), 4.0));
    let speeds: [[i32; 20]; 8] =
        std::array::from_fn(|lane| std::array::from_fn(|step| (lane * 20 + step).to_i32()));

    for code1 in [0, -1] {
        let pkt = server_packets::mon_race_info(code1, 15322, &monsters, &speeds);
        assert_eq!(pkt[0], server_packets::opcodes::MON_RACE_INFO);
        let mut r = PacketReader::new(&pkt[1..]);
        assert_eq!(r.read_i32_array::<3>(), Some([code1, 15322, 8]));
        for (lane, steps) in speeds.iter().enumerate() {
            let y = 181_875 + 58 * (7 - lane.to_i32());
            assert_eq!(
                r.read_i32_array::<8>(),
                Some([
                    1000 + lane.to_i32(),
                    1_000_030 + lane.to_i32(),
                    14_107,
                    y,
                    -3_566,
                    12_080,
                    y,
                    -3_566,
                ]),
                "lane {lane}: racer, display id, start and finish"
            );
            assert_eq!(r.read_f64(), Some(8.0 + lane.to_f64()), "collision height");
            assert_eq!(r.read_f64(), Some(4.0), "collision radius");
            assert_eq!(r.read_i32(), Some(120));
            for (step, &speed) in steps.iter().enumerate() {
                let want = if code1 == 0 { speed } else { 0 };
                assert_eq!(
                    r.read_u8().map(i32::from),
                    Some(want),
                    "lane {lane}, step {step}"
                );
            }
        }
        assert_eq!(r.read_u8(), None, "nothing after the last lane");
    }
}

fn race_world() -> World {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    world
}

#[test]
fn tick_at_zero_opens_a_race_with_eight_distinct_racers() {
    let mut world = race_world();

    monster_race::tick(&mut world);

    assert_eq!(world.monster_race.state, RaceState::AcceptingBets);
    assert!(world.monster_race.monsters.iter().all(|&o| o != 0));
    let mut templates = world.monster_race.monster_templates.to_vec();
    assert!(templates.iter().all(|&t| (31003..=31026).contains(&t)));
    templates.sort_unstable();
    templates.dedup();
    assert_eq!(templates.len(), 8, "eight distinct racer templates");
    assert!((1..=8).contains(&world.monster_race.first.0));
    assert_eq!(world.monster_race.countdown, 1);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::MonsterRaceTick)
    );
}

#[test]
fn sales_close_posts_the_odds() {
    let mut world = race_world();
    world.monster_race.countdown = 900;
    world.monster_race.bets.insert(1, 100);
    world.monster_race.bets.insert(2, 300);

    monster_race::tick(&mut world);

    assert_eq!(world.monster_race.state, RaceState::Waiting);
    assert_eq!(world.monster_race.odds.len(), 8);
    assert!((world.monster_race.odds[0] - 2.8).abs() < 1e-9);
}

#[test]
fn race_end_records_the_winner_clears_bets_and_advances() {
    let (mut world, mut db_rx) = race_world_db();
    monster_race::tick(&mut world);
    drain_db(&mut db_rx);
    let (winner, runner) = (world.monster_race.first.0, world.monster_race.second.0);
    world.monster_race.bets.insert(1, 50);
    world.monster_race.countdown = 1115;

    monster_race::tick(&mut world);

    assert_eq!(world.monster_race.state, RaceState::RaceEnd);
    let h = world.monster_race.history.last().unwrap();
    assert_eq!(h.first, winner);
    assert_eq!(h.second, runner);
    assert_eq!(world.monster_race.race_number, 2);
    assert!(world.monster_race.bets.values().all(|&v| v == 0));
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::SaveMdtHistory { race_id: 1, .. }))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::ClearMdtBets))
    );
}

#[test]
fn a_disabled_race_is_inert() {
    let (mut world, _tx, _rx, _link) = test_world();
    monster_race::tick(&mut world);
    assert_eq!(world.monster_race.state, RaceState::RaceEnd);
    commons::assert_empty!(world.scheduler.pending_tasks_for_test());
}

use data::model::monster_race::HistoryInfo;

pub(super) fn race_world_db() -> (World, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    world.id_pool = 0x4000_0000..0x4000_0100;
    insert_adena_template(&mut world);
    (world, db_rx)
}

#[test]
fn mdt_load_seeds_history_race_number_and_bets() {
    let mut world = race_world();
    world.monster_race.race_number = 0;
    monster_race::on_mdt_loaded(
        &mut world,
        vec![
            HistoryInfo {
                race_id: 1,
                first: 2,
                second: 3,
                odd_rate: 1.5,
            },
            HistoryInfo {
                race_id: 2,
                first: 4,
                second: 1,
                odd_rate: 2.0,
            },
        ],
        vec![(1, 100), (3, 50)],
    );
    assert_eq!(world.monster_race.race_number, 3);
    assert_eq!(world.monster_race.bets.get(&1), Some(&100));
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::MonsterRaceTick)
    );
}

#[test]
fn buying_a_ticket_charges_adena_pools_the_bet_and_mints_it() {
    let (mut world, _db) = race_world_db();
    world.monster_race.state = RaceState::AcceptingBets;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    ingame_player(&mut world, 1, 100, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 100, 57, 10_000);

    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 12");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 21");

    let inv = world.bag(100);
    let ticket = inv
        .items()
        .iter()
        .find(|i| i.item_id == 4443)
        .expect("ticket");
    assert_eq!(ticket.custom_type1, 3);
    assert_eq!(ticket.enchant_level, 1);
    assert_eq!(ticket.custom_type2, 5);
    assert_eq!(adena_of(&world, 100), 9_500);
    assert_eq!(world.monster_race.bets.get(&3), Some(&500));

    for step in ["BuyTicket 3", "BuyTicket 11", "BuyTicket 21"] {
        monster_race::race_bypass(&mut world, 1, 100, 600, step);
    }
    assert_eq!(adena_of(&world, 100), 9_400);
    assert_eq!(world.monster_race.bets.get(&3), Some(&600));
}

#[test]
fn cashing_a_winning_ticket_pays_out_and_consumes_it() {
    let (mut world, _db) = race_world_db();
    world.monster_race.history.push(HistoryInfo {
        race_id: 1,
        first: 3,
        second: 5,
        odd_rate: 2.0,
    });
    world.monster_race.race_number = 2;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    ingame_player(&mut world, 1, 100, 0, 0, 0);
    let oid = inventory::add_inventory_item(&mut world, 100, 4443, 1).unwrap()[0];
    world.bag_mut(100).set_ticket_fields(oid, 3, 1, 5);

    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {oid}"));

    assert!(world.bag(100).items().iter().all(|i| i.object_id != oid));
    assert_eq!(adena_of(&world, 100), 1_000);
}
