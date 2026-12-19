//! The raids on Anakim and on Lilith.

use super::talking_island_tests::{PLAYER, SPOT, event, npc_here, talk};
use super::tauti_tests::{RAID, appear, give_quest, pass, raid, strike};
use super::*;
use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{is_dead, update_admin_flags};
use crate::game_loop::npc::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::model::components::combat::Casting;
use crate::scripts::anakim_and_lilith::{ANAKIM, LILITH, returns_in};

const REMNANT: i32 = 19490;
const Q667: &str = "Q00667_HowToCoverShilensEyes";
const HOUR: i64 = 3_600_000;

struct Case {
    name: &'static str,
    boss: i32,
    index: usize,
    level: i32,
    cubics: [i32; 3],
    guards: usize,
    escort: &'static [(i32, usize)],
    chamber: (i32, i32),
}

const CASES: [Case; 2] = [
    Case {
        name: "Anakim",
        boss: ANAKIM,
        index: 0,
        level: 92,
        cubics: [31101, 31109, 31111],
        guards: 224,
        escort: &[(25287, 4), (25288, 4), (25289, 4)],
        chamber: (185_080, -12_613),
    },
    Case {
        name: "Lilith",
        boss: LILITH,
        index: 1,
        level: 87,
        cubics: [31118, 31124, 31110],
        guards: 251,
        escort: &[(25284, 4), (25285, 2)],
        chamber: (185_062, -9605),
    },
];

fn at_the_gate(case: &Case) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        case.boss,
        model::grand_boss::GrandBoss {
            boss_id: case.boss,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    world.cfg.grand_boss.anakim.min_players = 14;
    world.cfg.grand_boss.lilith.min_players = 14;
    for member in RAID {
        set_level(&mut world, member, case.level);
    }
    let gate = npc_here(&mut world, case.cubics[0]);
    (world, rx, gate)
}

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !is_dead(world, o));
    all
}

fn status(world: &World, case: &Case) -> i32 {
    grand_boss::status(world, case.boss).unwrap()
}

fn gather(world: &mut World, (x, y, z): (i32, i32, i32)) {
    for member in RAID {
        game_loop::death::teleport_player(world, member, x, y, z);
    }
    appear(world);
}

fn brought(world: &World, case: &Case) -> usize {
    let ids = match case.boss {
        ANAKIM => 21199..=21207,
        _ => 21178..=21186,
    };
    ids.map(|id| living(world, id).len()).sum()
}

/// In, past the remnants, and before the boss on the chamber's own floor.
fn to_the_boss(world: &mut World, case: &Case, gate: i32) -> i32 {
    talk(world, gate, case.name);
    appear(world);
    assert_eq!(status(world, case), 1);
    assert_eq!(brought(world, case), case.guards);
    let remnants = living(world, REMNANT);
    assert_eq!(remnants.len(), 2);
    npc_do_die(world, remnants[0], PLAYER);
    assert!(living(world, case.cubics[2]).is_empty());
    npc_do_die(world, remnants[1], PLAYER);
    let way_on = living(world, case.cubics[2])[0];
    let at = pos_of(world, way_on).unwrap();
    gather(world, at);
    talk(world, way_on, case.name);
    appear(world);
    assert_eq!(status(world, case), 2);
    let (x, y) = case.chamber;
    gather(world, (x + 100, y, -5520));
    living(world, case.boss)[0]
}

#[test]
fn the_gatekeepers_ask_for_a_raid() {
    for case in &CASES {
        let (mut world, mut rx, gate) = at_the_gate(case);
        let answer = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
            drain(rx);
            talk(world, gate, case.name);
            any_html(rx)
        };
        let limits = world.cfg.grand_boss.clone();
        world.cfg.grand_boss.anakim.min_players = 15;
        world.cfg.grand_boss.lilith.min_players = 15;
        assert!(answer(&mut world, &mut rx).contains("at least 15"));
        for of in [
            &mut world.cfg.grand_boss.anakim,
            &mut world.cfg.grand_boss.lilith,
        ] {
            (of.min_players, of.max_players) = (2, 13);
        }
        assert!(
            answer(&mut world, &mut rx).contains("needs 2 to 13"),
            "F233"
        );
        world.cfg.grand_boss = limits;
        set_level(&mut world, RAID[9], case.level + 4);
        assert!(answer(&mut world, &mut rx).contains("level must be"));
        set_level(&mut world, RAID[9], case.level);
        world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
        assert!(answer(&mut world, &mut rx).contains("Association Leader"));
        world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
        grand_boss::set_status(&mut world, case.boss, 3);
        assert!(answer(&mut world, &mut rx).contains("no point"));
    }
}

#[test]
fn the_two_raids() {
    for case in &CASES {
        let (mut world, _rx, gate) = at_the_gate(case);
        give_quest(&mut world, RAID[13], Q667, "1");
        let boss = to_the_boss(&mut world, case, gate);
        for &(npc, count) in case.escort {
            assert_eq!(living(&world, npc).len(), count);
        }
        // On the floor, which lies below the zone, one is inside.
        strike(&mut world, boss, 0.9);
        assert!(!is_dead(&world, PLAYER), "F233");
        set_position(&mut world, boss, SPOT);
        strike(&mut world, boss, 0.8);
        let (x, y, _) = pos_of(&world, boss).unwrap();
        assert_eq!((x, y), case.chamber);
        // Outside of it one is not.
        let here = pos_of(&world, PLAYER).unwrap();
        update_admin_flags(&mut world, PLAYER, |f| f.invul = false);
        set_position(&mut world, PLAYER, (here.0 - 3000, here.1, here.2));
        strike(&mut world, boss, 0.7);
        assert!(is_dead(&world, PLAYER));

        npc_do_die(&mut world, boss, RAID[1]);
        assert_eq!(status(&world, case), 3);
        assert!(living(&world, case.escort[0].0).is_empty());
        assert_eq!(quest_cond(&world, RAID[13], Q667), Some(2), "F233");
        let now = commons::util::now_millis();
        let back = world.grand_bosses[&case.boss].respawn_time - now;
        assert!(back > 0 && back <= 7 * 24 * HOUR);
        // His day may be minutes away by the wall clock; it comes below.
        let pending = world.scheduler.pending_for_test();
        world.scheduler = Default::default();
        for (tick, task) in pending {
            if !matches!(
                task,
                crate::scheduler::ScheduledTask::GrandBossRespawn { .. }
            ) {
                world.scheduler.schedule(tick, task);
            }
        }
        assert_eq!(living(&world, case.cubics[1]).len(), 1);
        pass(&mut world, 880);
        assert!(world.necropolis[case.index].is_some());
        pass(&mut world, 40);
        appear(&mut world);
        assert!(world.necropolis[case.index].is_none());
        let (x, y) = case.chamber;
        for member in &RAID[1..] {
            let at = pos_of(&world, *member).unwrap();
            assert!((at.0 - x).abs() + (at.1 - y).abs() > 5000, "F233");
        }
        assert!(living(&world, case.cubics[1]).is_empty() && brought(&world, case) == 0);
        assert_eq!(status(&world, case), 3);
        grand_boss::handle_grand_boss_respawn(&mut world, case.boss);
        assert_eq!(status(&world, case), 0);
        assert!(living(&world, case.boss).is_empty(), "he waits for a raid");
    }
}

#[test]
fn a_raid_called_off_leaves_nothing() {
    let case = &CASES[0];
    let (mut world, _rx, gate) = at_the_gate(case);
    to_the_boss(&mut world, case, gate);
    gather(&mut world, SPOT);
    pass(&mut world, 920);
    assert_eq!(status(&world, case), 0);
    assert!(living(&world, case.boss).is_empty());
    assert!(living(&world, case.escort[0].0).is_empty());
    assert!(living(&world, case.cubics[2]).is_empty(), "F233");
    // Both raids at once, and a boss back on his day while they are in.
    to_the_boss(&mut world, case, gate);
    grand_boss::set_status(&mut world, ANAKIM, 3);
    grand_boss::handle_grand_boss_respawn(&mut world, ANAKIM);
    appear(&mut world);
    assert_eq!(status(&world, case), 0);
    assert!(world.necropolis[0].is_none() && living(&world, ANAKIM).is_empty());
    let way_out = npc_here(&mut world, case.cubics[1]);
    set_position(&mut world, PLAYER, SPOT);
    event(&mut world, way_out, case.name, "exist");
    appear(&mut world);
    assert_ne!(pos_of(&world, PLAYER).unwrap(), SPOT);
}

#[test]
fn a_hurt_remnant_flees() {
    let case = &CASES[0];
    let (mut world, _rx, gate) = at_the_gate(case);
    talk(&mut world, gate, case.name);
    appear(&mut world);
    let remnant = living(&world, REMNANT)[0];
    let at = pos_of(&world, remnant).unwrap();
    gather(&mut world, at);
    let mut flees = false;
    for _ in 0..2000 {
        strike(&mut world, remnant, 0.2);
        flees = world.objects.has_component::<Casting>(&remnant);
        if flees {
            break;
        }
    }
    assert!(flees);
    for _ in 0..6 {
        pass(&mut world, 1);
    }
    let now = pos_of(&world, remnant).unwrap();
    assert!((now.0 - at.0).abs() + (now.1 - at.1).abs() > 50);
}

/// From Tuesday 21:00 and Saturday 16:00, or Thursday 21:00 and Saturday
/// 14:00. The epoch was a Thursday.
#[test]
fn their_days_of_the_week() {
    assert_eq!(returns_in(LILITH, 0), Some(21 * HOUR));
    assert_eq!(returns_in(LILITH, 21 * HOUR), Some(41 * HOUR));
    assert_eq!(returns_in(ANAKIM, 0), Some(64 * HOUR));
    assert_eq!(returns_in(ANAKIM, 64 * HOUR), Some(77 * HOUR));
    assert_eq!(returns_in(29001, 0), None);
}
