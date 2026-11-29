//! `MonsterRaceManager` and the `RaceManager` NPC: the speed roll and the
//! odds, the `MonRaceInfo` shape, the 1-second cycle and its derby lines,
//! the betting dialog, and the `mdt_*` persistence.

use super::*;
use crate::game_loop::character::inventory;

use std::collections::HashMap;

use crate::game_loop::activities::monster_race::{self, add_bet, calculate_odds, roll_speeds};
use crate::model::inventory::Inventory;
use crate::model::monster_race::{HistoryInfo, RaceState};
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;

use server_packets::sm_ids;

/// The eight lanes the install seeds at 0.
fn seeded_bets(world: &mut World) {
    for lane in 1..=8 {
        world.monster_race.bets.insert(lane, 0);
    }
}

#[test]
fn roll_speeds_picks_the_fastest_lane_as_the_winner() {
    let (speeds, first, second) = roll_speeds();
    let totals: Vec<i32> = speeds.iter().map(|lane| lane.iter().sum()).collect();
    let max = *totals.iter().max().unwrap();
    // A tie goes to the later lane (`total >= winnerDistance`).
    let last_max = totals.iter().rposition(|&t| t == max).unwrap();
    assert_eq!(first, last_max);
    assert!(totals[second] <= max);
    assert_ne!(first, second);
    for lane in &speeds {
        assert_eq!(lane[19], 100);
        assert!(lane[..19].iter().all(|&s| (65..=124).contains(&s)));
    }
}

/// One odd per stored lane, in lane order.
#[test]
fn calculate_odds_is_pari_mutuel_over_the_stored_lanes() {
    let mut bets = HashMap::new();
    bets.insert(2, 300);
    bets.insert(1, 100);
    let odds = calculate_odds(&bets);
    assert_eq!(odds.len(), 2);
    assert!((odds[0] - 2.8).abs() < 1e-9); // 400 * 0.7 / 100
    assert!((odds[1] - 1.25).abs() < 1e-9); // 0.93, floored to 1.25
    bets.insert(3, 0);
    assert_eq!(calculate_odds(&bets)[2], 0.0);
}

#[test]
fn add_bet_accumulates_per_lane() {
    let mut bets = HashMap::new();
    add_bet(&mut bets, 3, 100);
    add_bet(&mut bets, 3, 150);
    add_bet(&mut bets, 5, 50);
    assert_eq!(bets.get(&3), Some(&250));
    assert_eq!(bets.get(&5), Some(&50));
}

#[test]
fn mon_race_info_has_the_expected_wire_shape() {
    let monsters: [(i32, i32, f64, f64); 8] =
        std::array::from_fn(|i| (1000 + i as i32, 30 + i as i32, 8.0, 4.0));
    let speeds = [[70i32; 20]; 8];
    let pkt = server_packets::mon_race_info(0, 15322, &monsters, &speeds);

    assert_eq!(pkt[0], server_packets::opcodes::MON_RACE_INFO);
    // header (op + 2 codes + count) + 8 * (8 ints + 2 doubles + 1 int + 20 bytes)
    assert_eq!(pkt.len(), 13 + 8 * (32 + 16 + 4 + 20));
}

// --- The cycle ---

/// A test world with the race enabled (dist ships it off), race #1.
fn race_world() -> World {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    world
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    pkts.iter().filter_map(|p| sysmsg_id(p)).collect()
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
    assert!(world.monster_race.first < 8);
    assert_eq!(world.monster_race.countdown, 1);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::MonsterRaceTick)
    );
}

/// The derby lines reach a player on the track, not one outside; a
/// servitor on the track sends its owner each line once more.
#[test]
fn the_derby_lines_reach_the_track() {
    let mut world = race_world();
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::DerbyTrack,
        0,
        1000,
        0,
        1000,
    );
    let mut inside = ingame_player(&mut world, 1, 101, 100, 100, 0);
    let mut outside = ingame_player(&mut world, 2, 102, 5000, 5000, 0);
    drain(&mut inside);
    drain(&mut outside);

    world.monster_race.countdown = 30;
    monster_race::tick(&mut world);
    assert_eq!(
        sm_ids_of(&drain(&mut inside)),
        vec![sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1]
    );
    assert!(drain(&mut outside).is_empty());

    add_test_npc(&mut world, 900, 31003, "Servitor", 1, 200, 200, 0);
    world.objects.add_components(
        &102,
        model::components::summons::SummonRef {
            servitor: Some(900),
            pet: None,
        },
    );
    world.monster_race.countdown = 300;
    monster_race::tick(&mut world);
    assert_eq!(
        sm_ids_of(&drain(&mut outside)),
        vec![
            sm_ids::NOW_SELLING_TICKETS_FOR_MONSTER_RACE_S1,
            sm_ids::TICKET_SALES_FOR_MONSTER_RACE_S1_ARE_CLOSED
        ]
    );
}

#[test]
fn sales_close_posts_the_odds() {
    let mut world = race_world();
    seeded_bets(&mut world);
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
    let mut world = race_world();
    seeded_bets(&mut world);
    monster_race::tick(&mut world); // countdown 0: racers, speeds, history row
    let (winner, runner) = (world.monster_race.first, world.monster_race.second);
    world.monster_race.bets.insert(1, 50);
    world.monster_race.odds = calculate_odds(&world.monster_race.bets);
    world.monster_race.countdown = 1115;

    monster_race::tick(&mut world);

    assert_eq!(world.monster_race.state, RaceState::RaceEnd);
    let h = world.monster_race.history.last().unwrap();
    assert_eq!((h.first, h.second), (winner as i32, runner as i32));
    assert_eq!(world.monster_race.race_number, 2);
    assert_eq!(world.monster_race.countdown, 1116);
    assert!(world.monster_race.bets.values().all(|&v| v == 0));
}

/// No odd for the winner's index: Java throws before the countdown moves,
/// so the race end comes round again.
#[test]
fn a_race_end_without_odds_repeats() {
    let mut world = race_world();
    monster_race::tick(&mut world);
    world.monster_race.countdown = 1115;
    monster_race::tick(&mut world);
    assert_eq!(world.monster_race.countdown, 1115);
    assert_eq!(world.monster_race.race_number, 1);
}

#[test]
fn a_disabled_race_is_inert() {
    let (mut world, _tx, _rx, _link) = test_world(); // AllowRace defaults false
    monster_race::tick(&mut world);
    assert_eq!(world.monster_race.state, RaceState::RaceEnd);
    assert!(world.scheduler.pending_tasks_for_test().is_empty());
}

// --- Betting, payout, persistence ---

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
    // The first beat runs at once (delay 0) and opens the race.
    assert_eq!(world.monster_race.state, RaceState::AcceptingBets);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::MonsterRaceTick)
    );
}

/// Essence has no item 4443: the purchase spends the adena and clears the
/// picks, then stops; no ticket, no bet.
#[test]
fn buying_a_ticket_spends_the_adena_and_stops() {
    let (mut world, _db) = race_world_db();
    world.monster_race.state = RaceState::AcceptingBets;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let mut out = ingame_player(&mut world, 1, 100, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 100, 57, 10_000);

    // Lane 3, price tier 2 (500 adena), then the purchase.
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 12");
    drain(&mut out);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 21");

    let pkts = drain(&mut out);
    assert!(sm_ids_of(&pkts).contains(&sm_ids::YOU_HAVE_SPENT_S1_ADENA));
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
    );
    assert_eq!(race_adena(&world, 100), 9_500);
    let inv = world.objects.get_component::<Inventory>(&100).unwrap();
    assert!(inv.items().iter().all(|i| i.item_id != 4443));
    assert!(!world.monster_race.bets.contains_key(&3));
    assert_eq!(
        world
            .objects
            .get_component::<model::components::player::RaceTicket>(&100)
            .unwrap()
            .0,
        [0, 0]
    );
}

/// A bypass number that does not parse throws in Java: nothing is sent.
#[test]
fn an_unparsable_ticket_step_sends_nothing() {
    let (mut world, _db) = race_world_db();
    world.monster_race.state = RaceState::AcceptingBets;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let mut out = ingame_player(&mut world, 1, 100, 0, 0, 0);
    drain(&mut out);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket x");
    assert!(drain(&mut out).is_empty());
}

/// A ticket's race is `history[raceId - 1]`; the winner is the stored
/// index plus one.
#[test]
fn cashing_a_winning_ticket_pays_out_and_consumes_it() {
    let (mut world, _db) = race_world_db();
    // Race 1 was won by lane 3 (index 2) at 2.0x; race 2 is current.
    world.monster_race.history.push(HistoryInfo {
        race_id: 1,
        first: 2,
        second: 5,
        odd_rate: 2.0,
    });
    world.monster_race.race_number = 2;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let mut out = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let oid = inventory::add_inventory_item(&mut world, 100, 4443, 1).unwrap()[0];
    world
        .objects
        .get_component_mut::<Inventory>(&100)
        .unwrap()
        .set_ticket_fields(oid, 3, 1, 5);
    drain(&mut out);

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
    let ids = sm_ids_of(&drain(&mut out));
    assert!(ids.contains(&sm_ids::YOU_HAVE_OBTAINED_S1_ADENA_2));
}

#[test]
fn finish_race_persists_history_and_clears_bets() {
    let (mut world, mut db_rx) = race_world_db();
    seeded_bets(&mut world);
    monster_race::tick(&mut world); // countdown 0: open race 1
    world.monster_race.odds = calculate_odds(&world.monster_race.bets);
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
