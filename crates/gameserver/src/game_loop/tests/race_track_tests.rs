//! The Monster Race: whose lane wins, what the track hears, the tickets.

use super::*;
use crate::game_loop::activities::monster_race;
use crate::game_loop::character::inventory;
use data::model::monster_race::{HistoryInfo, RaceState};
use network::server_packets::{opcodes, sm_ids};

/// The Monster Race reads a monster's lane as its index plus one, as Java's
/// every reader does: the dialog names `getMonsters()[lane - 1]`, so the
/// winner's lane must be the fastest index plus one (ties to the later lane).
#[test]
fn the_winning_lane_is_the_fastest_monsters_index_plus_one() {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    monster_race::tick(&mut world);
    let totals: Vec<i32> = world
        .monster_race
        .speeds
        .iter()
        .map(|s| s.iter().sum())
        .collect();
    let best = *totals.iter().max().unwrap();
    let index = totals.iter().rposition(|&t| t == best).unwrap();
    assert_eq!(world.monster_race.first, (index as i32 + 1, best));
}

/// The race track hears the race through system messages (816, 824, …) and
/// the start through the two sounds, as Java's `Announcement` sends them.
#[test]
fn the_race_track_hears_system_messages_and_the_start_sounds() {
    let (mut world, _db, _l) = quest_test_world();
    world.data = dist::game_data_owned();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 1;
    let mut rx = ingame_player(&mut world, 1, 0x1000_0044, 13_000, 182_000, -3550);
    drain(&mut rx);

    monster_race::tick(&mut world);
    let out = drain(&mut rx);
    assert_eq!(ids_after_opcode(&out, opcodes::SYSTEM_MESSAGE), [816]);
    assert!(out.iter().any(|p| p[0] == opcodes::MON_RACE_INFO));
    assert!(!out.iter().any(|p| p[0] == opcodes::SAY2));

    world.monster_race.countdown = 900;
    monster_race::tick(&mut world);
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        [816, 819]
    );

    world.monster_race.countdown = 1080;
    monster_race::tick(&mut world);
    let out = drain(&mut rx);
    assert_eq!(ids_after_opcode(&out, opcodes::SYSTEM_MESSAGE), [824]);
    assert_eq!(
        out.iter().filter(|p| p[0] == opcodes::PLAY_SOUND).count(),
        2
    );
}

fn race() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 2;
    world.id_pool = 0x8000_0000..0x8000_0100;
    insert_adena_template(&mut world);
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    (world, rx)
}

fn race_ticket(world: &mut World, race_id: i32, lane: i32) -> i32 {
    let oid = inventory::add_inventory_item(world, 100, 4443, 1).unwrap()[0];
    world.bag_mut(100).set_ticket_fields(oid, lane, race_id, 5);
    oid
}

fn has_item(world: &World, oid: i32) -> bool {
    world.bag(100).items().iter().any(|i| i.object_id == oid)
}

/// `CalculateWin`: "$s1 disappeared.", "You have earned $s1 adena.", and the
/// first page again; a ticket of the race still running is not cashed.
#[test]
fn cashing_a_ticket_speaks_and_a_running_races_ticket_is_kept() {
    let (mut world, mut rx) = race();
    world.monster_race.history.push(HistoryInfo {
        race_id: 1,
        first: 3,
        second: 5,
        odd_rate: 2.0,
    });
    world.monster_race.history.push(HistoryInfo {
        race_id: 2,
        ..Default::default()
    });
    let live = race_ticket(&mut world, 2, 1);
    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {live}"));
    assert!(has_item(&world, live), "the running race's ticket stays");

    let won = race_ticket(&mut world, 1, 3);
    drain(&mut rx);
    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {won}"));
    assert!(!has_item(&world, won));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_DISAPPEARED));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert!(has_opcode(&out, opcodes::NPC_HTML_MESSAGE));
}

/// Lanes are 1–8 and prices 11–18 (Java takes 9 and overruns at 19); and the
/// verbs belong to the Race Manager only.
#[test]
fn a_ticket_names_a_real_lane_at_the_race_manager_only() {
    let (mut world, _rx) = race();
    world.monster_race.state = RaceState::AcceptingBets;
    inventory::add_inventory_item(&mut world, 100, 57, 10_000);
    let ticket = |world: &World| {
        world
            .objects
            .get_component::<data::model::components::player::RaceTicket>(&100)
            .map_or([0, 0], |t| t.0)
    };
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 9");
    assert_eq!(ticket(&world), [0, 0]);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 19");
    assert_eq!(ticket(&world), [0, 0], "19 starts over");

    add_test_npc(&mut world, 601, 30001, "Merchant", 70, 0, 0, 0);
    monster_race::race_bypass(&mut world, 1, 100, 601, "BuyTicket 3");
    assert_eq!(ticket(&world), [0, 0], "not at a merchant");
}
