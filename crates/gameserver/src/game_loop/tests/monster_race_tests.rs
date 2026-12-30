//! Monster Race Track (G26.5) — the pure race math (speed roll + winner, odds),
//! the `MonRaceInfo` packet shape, and the 1-second race-cycle state machine.
//! Betting + payout via the RaceManager NPC are slice 4.

use super::*;
use crate::game_loop::character::inventory;

use rustc_hash::FxHashMap;

use crate::game_loop::activities::monster_race::{self, calculate_odds, roll_speeds};
use crate::game_loop::scheduler::ScheduledTask;
use data::model::monster_race::RaceState;
use network::server_packets;

#[test]
fn roll_speeds_picks_the_fastest_lane_as_the_winner() {
    let (world, ..) = test_world();
    let (speeds, first, second) = roll_speeds(&world);

    // Totals per lane (monster index i → lane i + 1, as Java reads it).
    let totals: Vec<(i32, i32)> = (0..8)
        .map(|i| (i as i32 + 1, speeds[i].iter().sum()))
        .collect();
    let max = totals.iter().map(|&(_, t)| t).max().unwrap();
    assert_eq!(first.1, max, "first place has the highest total speed");
    assert!(totals.iter().any(|&(lane, t)| lane == first.0 && t == max));
    assert!(first.1 >= second.1, "first outranks second");
    assert!((1..=8).contains(&first.0) && (1..=8).contains(&second.0));
    // Every step is in [65, 124] except the flat-100 finish.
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
    assert!((odds[1] - 1.25).abs() < 1e-9); // the 1.25 floor
    assert_eq!(odds[2], 0.0); // no bets on lane 3
}

/// `MonRaceInfo`: the two codes and the count, then per lane the racer, its
/// track line and collision, and the twenty speed steps — which are sent only
/// while the race is being set up (`code1 == 0`).
#[test]
fn mon_race_info_writes_each_lane_in_javas_order() {
    use commons::network::PacketReader;
    let monsters: [(i32, i32, f64, f64); 8] =
        std::array::from_fn(|i| (1000 + i as i32, 30 + i as i32, 8.0 + i as f64, 4.0));
    let speeds: [[i32; 20]; 8] =
        std::array::from_fn(|lane| std::array::from_fn(|step| (lane * 20 + step) as i32));

    for code1 in [0, -1] {
        let pkt = server_packets::mon_race_info(code1, 15322, &monsters, &speeds);
        assert_eq!(pkt[0], server_packets::opcodes::MON_RACE_INFO);
        let mut r = PacketReader::new(&pkt[1..]);
        assert_eq!(r.read_i32_array::<3>(), Some([code1, 15322, 8]));
        for (lane, steps) in speeds.iter().enumerate() {
            let y = 181_875 + 58 * (7 - lane as i32);
            assert_eq!(
                r.read_i32_array::<8>(),
                Some([
                    1000 + lane as i32,
                    1_000_030 + lane as i32,
                    14_107,
                    y,
                    -3_566,
                    12_080,
                    y,
                    -3_566,
                ]),
                "lane {lane}: racer, display id, start and finish"
            );
            assert_eq!(r.read_f64(), Some(8.0 + lane as f64), "collision height");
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

// --- The 1-second race-cycle state machine (slice 3b) ---

/// A test world with the race enabled (dist ships it off), race #1.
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
    templates.sort();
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
    assert!((world.monster_race.odds[0] - 2.8).abs() < 1e-9); // 400*0.7/100
}

#[test]
fn race_end_records_the_winner_clears_bets_and_advances() {
    let mut world = race_world();
    monster_race::tick(&mut world); // countdown 0: spawn + roll + history row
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
}

#[test]
fn a_disabled_race_is_inert() {
    let (mut world, _tx, _rx, _link) = test_world(); // AllowRace defaults false
    monster_race::tick(&mut world);
    assert_eq!(world.monster_race.state, RaceState::RaceEnd); // unchanged default
    assert!(world.scheduler.pending_tasks_for_test().is_empty());
}

// --- Betting + payout + persistence (slice 4) ---

use data::model::inventory::Inventory;
use data::model::monster_race::HistoryInfo;

fn race_world_db() -> (World, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    world.id_pool = 0x8000_0000..0x8000_0100;
    insert_adena_template(&mut world);
    (world, db_rx)
}

fn race_adena(world: &World, oid: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |i| i.adena())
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
    assert_eq!(world.monster_race.race_number, 3); // 2 records + 1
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

    // Pick lane 3, price tier 2 (500 adena), then confirm-buy.
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 12");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 21");

    let inv = world.objects.get_component::<Inventory>(&100).unwrap();
    let ticket = inv
        .items()
        .iter()
        .find(|i| i.item_id == 4443)
        .expect("ticket");
    assert_eq!(ticket.custom_type1, 3); // lane
    assert_eq!(ticket.enchant_level, 1); // race number
    assert_eq!(ticket.custom_type2, 5); // 500 / 100
    assert_eq!(race_adena(&world, 100), 9_500); // 10000 - 500
    assert_eq!(world.monster_race.bets.get(&3), Some(&500));

    // A second ticket on the lane (tier 1, 100 adena) adds to its pool.
    for step in ["BuyTicket 3", "BuyTicket 11", "BuyTicket 21"] {
        monster_race::race_bypass(&mut world, 1, 100, 600, step);
    }
    assert_eq!(race_adena(&world, 100), 9_400);
    assert_eq!(world.monster_race.bets.get(&3), Some(&600));
}

#[test]
fn cashing_a_winning_ticket_pays_out_and_consumes_it() {
    let (mut world, _db) = race_world_db();
    // Race 1 was won by lane 3 at 2.0x; race 2 is current.
    world.monster_race.history.push(HistoryInfo {
        race_id: 1,
        first: 3,
        second: 5,
        odd_rate: 2.0,
    });
    world.monster_race.race_number = 2;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    ingame_player(&mut world, 1, 100, 0, 0, 0);
    // A race-1 ticket on lane 3, 500-adena bet (ct2 = 5).
    let oid = inventory::add_inventory_item(&mut world, 100, 4443, 1).unwrap()[0];
    world
        .objects
        .get_component_mut::<Inventory>(&100)
        .unwrap()
        .set_ticket_fields(oid, 3, 1, 5);

    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {oid}"));

    assert!(
        world
            .objects
            .get_component::<Inventory>(&100)
            .unwrap()
            .items()
            .iter()
            .all(|i| i.object_id != oid)
    );
    assert_eq!(race_adena(&world, 100), 1_000); // 500 * 2.0
}

#[test]
fn finish_race_persists_history_and_clears_bets() {
    let (mut world, mut db_rx) = race_world_db();
    monster_race::tick(&mut world); // countdown 0: open race 1
    drain_db(&mut db_rx);
    world.monster_race.countdown = 1115;

    monster_race::tick(&mut world);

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
