//! Queen Ramona in the controller room, and quests 10858 and 10569.

use super::talking_island_tests::{PLAYER, SPOT};
use super::tauti_tests::{RAID, appear, casts, give_quest, pass, raid, strike};
use super::*;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::helpers::{in_zone, is_dead};
use crate::game_loop::npc::npc_do_die;
use crate::game_loop::quests::{handle_creature_see_sweep, notify_attack};
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::upkeep::global_vars;
use crate::model::components::player::AdminFlags;
use crate::model::components::stats::Vitals;
use crate::scripts::ramona::{self, RAMONA, ROOM};

const CONTROLLER: i32 = 19642;
const IMAGE: i32 = 19648;
const FIRST: i32 = 26141;
const SECOND: i32 = 26142;
const ESCORT: [i32; 4] = [26144, 26145, 26146, 26147];
const PLACE: (i32, i32, i32) = (86_432, 171_983, -10_592);
const DOOR: i32 = 22_230_711;
const Q10858: &str = "Q10858_QueenRamonaControllerOfTheVessel";
const Q10569: &str = "Q10569_DeclarationOfWar";

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !is_dead(world, o));
    all
}

fn put(world: &mut World, members: &[i32], at: (i32, i32, i32)) {
    for &member in members {
        set_position(world, member, at);
        world.set_player_region(member, crate::world::region_of(at.0, at.1));
    }
}

const BESIDE: (i32, i32, i32) = (PLACE.0 - 600, PLACE.1, PLACE.2);

fn room() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    for member in RAID {
        set_level(&mut world, member, 102);
    }
    ramona::start(&mut world);
    let controller = living(&world, CONTROLLER)[0];
    (world, rx, controller)
}

/// The raid breaks the Controller; the Queen in her first form.
fn to_queen(world: &mut World, controller: i32) -> i32 {
    put(world, &RAID, BESIDE);
    handle_creature_see_sweep(world);
    pass(world, 12);
    assert!(world.ramona.is_some());
    npc_do_die(world, controller, PLAYER);
    pass(world, 7);
    living(world, FIRST)[0]
}

fn escort(world: &World) -> Vec<i32> {
    ESCORT.iter().flat_map(|&n| living(world, n)).collect()
}

fn share(world: &World, oid: i32) -> f64 {
    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    v.cur_hp / f64::from(v.max_hp)
}

#[test]
fn seven_open_the_fight() {
    let (mut world, mut rx, controller) = room();
    let invul = |world: &World| {
        let flags = world.objects.get_component::<AdminFlags>(&controller);
        flags.unwrap().invul
    };
    put(&mut world, &RAID[..6], BESIDE);
    handle_creature_see_sweep(&mut world);
    pass(&mut world, 25);
    assert!(
        invul(&world) && world.ramona.is_none(),
        "F241: only players"
    );
    drain(&mut rx);
    notify_attack(&mut world, PLAYER, controller, CONTROLLER, None, false, 1.0);
    let out = drain(&mut rx);
    assert!(super::ai_others_tests::says(&out, 3_000_097));
    put(&mut world, &RAID[6..7], BESIDE);
    pass(&mut world, 11);
    assert!(!invul(&world));
    // One more comes into its sight.
    put(&mut world, &RAID[7..8], BESIDE);
    handle_creature_see_sweep(&mut world);
    pass(&mut world, 11);
    assert!(!invul(&world), "F241");

    // Nobody does anything: out with them, and it waits again.
    pass(&mut world, 900);
    appear(&mut world);
    let zone = world.data.zone_data.by_id(ROOM).unwrap();
    assert!(!RAID.iter().any(|&m| in_zone(&world, m, zone)));
    assert!(world.ramona.is_none());
    let anew = living(&world, CONTROLLER);
    assert!(anew.len() == 1 && anew[0] != controller);
    to_queen(&mut world, anew[0]);
    assert!(living(&world, IMAGE).is_empty());
}

#[test]
fn the_queen_changes_twice_and_falls() {
    let (mut world, _rx, controller) = room();
    give_quest(&mut world, PLAYER, Q10858, "1");
    let door = test_door(DOOR, crate::data::door_data::DoorOpenMethod::ByItem);
    model::door::spawn_door_for_test(&mut world, door);
    world.geo.doors.set_open(DOOR, true);
    let first = to_queen(&mut world, controller);
    assert!(!world.geo.doors.is_open(DOOR), "the door shuts");
    strike(&mut world, first, 0.8);
    assert_eq!(living(&world, FIRST), [first]);
    // Far below both marks at one blow: every form still has its turn.
    strike(&mut world, first, 0.2);
    pass(&mut world, 2);
    let second = living(&world, SECOND)[0];
    assert!((share(&world, second) - 0.75).abs() < 0.01);
    assert!(pos_of(&world, first).is_none());
    pass(&mut world, 5);
    let guards = escort(&world);
    assert_eq!(guards.len(), 7, "F241");
    assert!(guards.iter().all(|g| {
        let hated = world.objects.get_component::<model::npc::AggroList>(g);
        hated.is_some_and(|a| !a.0.is_empty())
    }));
    // Killed outright, and not by a player.
    npc_do_die(&mut world, second, 0);
    pass(&mut world, 2);
    let third = living(&world, RAMONA)[0];
    assert!((share(&world, third) - 0.5).abs() < 0.01);
    assert!(pos_of(&world, second).is_none());
    pass(&mut world, 5);
    assert!(escort(&world).len() > 7);

    npc_do_die(&mut world, third, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10858), Some(2));
    let back = global_vars::get_i64(&world, "RamonaRespawn", 0) - commons::util::now_millis();
    let hour = 3_600_000;
    assert!((24 * hour - 60_000..=120 * hour).contains(&back), "{back}");
    pass(&mut world, 91);
    appear(&mut world);
    assert!(world.ramona.is_none() && escort(&world).is_empty());
    assert!(living(&world, CONTROLLER).is_empty() && living(&world, RAMONA).is_empty());
    assert_eq!(living(&world, IMAGE).len(), 1);
    let zone = world.data.zone_data.by_id(ROOM).unwrap();
    assert!(!RAID.iter().any(|&m| in_zone(&world, m, zone)));
    // A restart before her day, and one after it.
    ramona::start(&mut world);
    assert!(living(&world, CONTROLLER).is_empty());
    global_vars::set(&mut world, "RamonaRespawn", 1);
    ramona::start(&mut world);
    assert_eq!(living(&world, CONTROLLER).len(), 1);
}

#[test]
fn q10569_wants_the_queen() {
    let (mut world, _rx, controller) = room();
    give_quest(&mut world, PLAYER, Q10569, "4");
    let mut queen = to_queen(&mut world, controller);
    for next in [SECOND, RAMONA] {
        npc_do_die(&mut world, queen, PLAYER);
        assert_eq!(quest_cond(&world, PLAYER, Q10569), Some(4));
        pass(&mut world, 2);
        queen = living(&world, next)[0];
    }
    npc_do_die(&mut world, queen, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10569), Some(5));
}

#[test]
fn the_generators_strengthen_her() {
    let (mut world, _rx, controller) = room();
    let queen = to_queen(&mut world, controller);
    for member in RAID {
        assert!(!has_buff(&world, member, 16731));
    }
    for (i, skill) in [16731, 16732, 16733].into_iter().enumerate() {
        assert!(!has_buff(&world, queen, skill));
        let event = format!("GENERATOR_{}", i + 1);
        game_loop::quests::timers::add(&mut world, "Ramona", &event, 100, 0, 0, false);
        pass(&mut world, 1);
        assert!(has_buff(&world, queen, skill), "F241: {skill}");
        assert!(!has_buff(&world, PLAYER, skill));
    }
}

#[test]
fn her_blows_are_those_of_her_form() {
    let (mut world, _rx, controller) = room();
    let mut queen = to_queen(&mut world, controller);
    let blows = [16642, 16641, 16644, 16645, 16646, 16647];
    for (next, count, health) in [(SECOND, 3, 0.9), (RAMONA, 4, 0.7), (0, 6, 0.4)] {
        strike(&mut world, queen, health);
        let mut seen = casts(&mut world, queen, None, 90);
        // Those of her template come from the ordinary monster AI.
        seen.retain(|s| !(16674..=16676).contains(s));
        assert!(seen.len() > 10, "she goes on by herself: {seen:?}");
        assert!(seen.iter().all(|s| blows[..count].contains(s)), "{seen:?}");
        seen.sort();
        seen.dedup();
        assert!(seen.len() > 1);
        if next != 0 {
            npc_do_die(&mut world, queen, 0);
            pass(&mut world, 2);
            queen = living(&world, next)[0];
        }
    }
    put(&mut world, &RAID, SPOT);
}
