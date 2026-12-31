//! The raids on Anakim and on Lilith.

use super::*;
use crate::game_loop::helpers::{is_dead, update_admin_flags};
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{ANAKIM, LILITH};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::scheduler::Scheduler;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{
    PLAYER, RAID, SPOT, appear, give_quest, npc_here, raid, strike,
};
use crate::scripts::ai::bosses::anakim_and_lilith::returns_in;
use data::model::components::combat::Casting;

const REMNANT: i32 = 19490;
/// The spell that carries a remnant away.
const FLIGHT: i32 = 23303;
const Q667: &str = "Q00667_HowToCoverShilensEyes";
const HOUR: i64 = 3_600_000;

pub(super) struct Case {
    name: &'static str,
    pub(super) boss: i32,
    index: usize,
    level: i32,
    cubics: [i32; 3],
    guards: usize,
    pub(super) escort: &'static [(i32, usize)],
    chamber: (i32, i32),
}

pub(super) const CASES: [Case; 2] = [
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

pub(super) fn at_the_gate(case: &Case) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world
        .grand_bosses
        .insert(case.boss, test_grand_boss(case.boss));
    world.cfg.grand_boss.anakim.min_players = 14;
    world.cfg.grand_boss.lilith.min_players = 14;
    for member in RAID {
        set_level(&mut world, member, case.level);
    }
    let gate = npc_here(&mut world, case.cubics[0]);
    (world, rx, gate)
}

fn raid_status(world: &World, case: &Case) -> i32 {
    grand_boss::status(world, case.boss).unwrap()
}

pub(crate) fn gather(world: &mut World, (x, y, z): (i32, i32, i32)) {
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
pub(super) fn to_the_boss(world: &mut World, case: &Case, gate: i32) -> i32 {
    talk(world, gate, case.name);
    appear(world);
    assert_eq!(raid_status(world, case), 1);
    assert_eq!(brought(world, case), case.guards);
    let remnants = living(world, REMNANT);
    assert_eq!(remnants.len(), 2);
    npc_do_die(world, remnants[0], PLAYER);
    commons::assert_empty!(living(world, case.cubics[2]));
    npc_do_die(world, remnants[1], PLAYER);
    let way_on = living(world, case.cubics[2])[0];
    let at = pos_of(world, way_on).unwrap();
    gather(world, at);
    talk(world, way_on, case.name);
    appear(world);
    assert_eq!(raid_status(world, case), 2);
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

/// F233: the chamber's floor lies below its zone, and one on it is inside.
/// Outside of it a raider dies, and the boss is put back in his place.
#[test]
fn the_boss_and_the_raid_keep_to_the_chamber() {
    for case in &CASES {
        let name = case.name;
        let (mut world, _rx, gate) = at_the_gate(case);
        let boss = to_the_boss(&mut world, case, gate);
        for &(npc, count) in case.escort {
            assert_eq!(living(&world, npc).len(), count, "{name}: escort {npc}");
        }
        strike(&mut world, boss, 0.9);
        assert!(!is_dead(&world, PLAYER), "{name}: inside, on the floor");
        set_position(&mut world, boss, SPOT);
        strike(&mut world, boss, 0.8);
        let (x, y, _) = at(&world, boss);
        assert_eq!((x, y), case.chamber, "{name}: the boss is put back");

        let here = at(&world, PLAYER);
        update_admin_flags(&mut world, PLAYER, |f| f.invul = false);
        set_position(&mut world, PLAYER, (here.0 - 3000, here.1, here.2));
        strike(&mut world, boss, 0.7);
        assert!(is_dead(&world, PLAYER), "{name}: outside");
    }
}

/// The boss's death pays the quest (F233: to the far member of the raid too),
/// opens the way out, and quarter of an hour later sends everyone home.
#[test]
fn a_boss_killed_ends_the_raid_until_his_day() {
    for case in &CASES {
        let name = case.name;
        let (mut world, _rx, gate) = at_the_gate(case);
        give_quest(&mut world, RAID[13], Q667, "1");
        let boss = to_the_boss(&mut world, case, gate);

        npc_do_die(&mut world, boss, RAID[1]);
        assert_eq!(raid_status(&world, case), 3, "{name}: killed");
        assert!(living(&world, case.escort[0].0).is_empty(), "{name}");
        assert_eq!(quest_cond(&world, RAID[13], Q667), Some(2), "{name}: F233");
        let now = commons::util::now_millis();
        let back = world.grand_bosses[&case.boss].respawn_time - now;
        assert!(
            back > 0 && back <= 7 * 24 * HOUR,
            "{name}: back in {back} ms"
        );
        // His day may be minutes away by the wall clock; it comes below.
        let pending = world.scheduler.pending_for_test();
        world.scheduler = Scheduler::default();
        for (tick, task) in pending {
            if !matches!(
                task,
                crate::game_loop::scheduler::ScheduledTask::GrandBossRespawn { .. }
            ) {
                world.scheduler.schedule(tick, task);
            }
        }
        assert_eq!(living(&world, case.cubics[1]).len(), 1, "{name}: way out");

        pass(&mut world, 880);
        assert!(world.necropolis[case.index].is_some(), "{name}: not yet");
        pass(&mut world, 40);
        appear(&mut world);
        assert!(world.necropolis[case.index].is_none(), "{name}: over");
        let (x, y) = case.chamber;
        for &member in &RAID {
            let to = at(&world, member);
            assert!(
                (to.0 - x).abs() + (to.1 - y).abs() > 5000,
                "{name}: F233, {member} is still inside"
            );
        }
        assert!(living(&world, case.cubics[1]).is_empty(), "{name}: way out");
        assert_eq!(brought(&world, case), 0, "{name}: the guards");
        assert_eq!(raid_status(&world, case), 3, "{name}: until his day");
        grand_boss::handle_grand_boss_respawn(&mut world, case.boss);
        assert_eq!(raid_status(&world, case), 0, "{name}: his day");
        assert!(
            living(&world, case.boss).is_empty(),
            "{name}: he waits for a raid"
        );
    }
}

#[test]
fn a_raid_called_off_leaves_nothing() {
    let case = &CASES[0];
    let (mut world, _rx, gate) = at_the_gate(case);
    to_the_boss(&mut world, case, gate);
    gather(&mut world, SPOT);
    pass(&mut world, 920);
    assert_eq!(raid_status(&world, case), 0);
    commons::assert_empty!(living(&world, case.boss));
    commons::assert_empty!(living(&world, case.escort[0].0));
    assert!(living(&world, case.cubics[2]).is_empty(), "F233");
    // Both raids at once, and a boss back on his day while they are in.
    to_the_boss(&mut world, case, gate);
    grand_boss::set_status(&mut world, ANAKIM, 3);
    grand_boss::handle_grand_boss_respawn(&mut world, ANAKIM);
    appear(&mut world);
    assert_eq!(raid_status(&world, case), 0);
    assert!(world.necropolis[0].is_none() && living(&world, ANAKIM).is_empty());
    let way_out = npc_here(&mut world, case.cubics[1]);
    set_position(&mut world, PLAYER, SPOT);
    event(&mut world, way_out, case.name, "exist");
    appear(&mut world);
    assert_ne!(pos_of(&world, PLAYER).unwrap(), SPOT);
}

/// Below 30% HP, on a roll above 95.
#[test]
fn a_hurt_remnant_flees() {
    let case = &CASES[0];
    let (mut world, _rx, gate) = at_the_gate(case);
    talk(&mut world, gate, case.name);
    appear(&mut world);
    let remnant = living(&world, REMNANT)[0];
    let from = at(&world, remnant);
    gather(&mut world, from);
    let flees = |world: &World| {
        world
            .objects
            .get_component::<Casting>(&remnant)
            .is_some_and(|c| c.0.skill_id == FLIGHT)
    };
    for (roll, flight) in [(95, false), (96, true)] {
        world.force_rolls([roll; 200]);
        strike(&mut world, remnant, 0.2);
        world.clear_forced_rolls();
        assert_eq!(flees(&world), flight, "a roll of {roll}");
    }
    for _ in 0..6 {
        pass(&mut world, 1);
    }
    let now = at(&world, remnant);
    assert!((now.0 - from.0).abs() + (now.1 - from.1).abs() > 50);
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
