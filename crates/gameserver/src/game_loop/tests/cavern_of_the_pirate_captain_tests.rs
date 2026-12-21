//! The Cavern of the Pirate Captain: the candles, Zaken and his jewels.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, event, npc_here};
use super::tauti_tests::{RAID, appear, pass, raid};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};

const SCRIPT: &str = "CavernOfThePirateCaptain";
const ELAPSED_TIME: i32 = 1911119;
/// In order: his id, and the Doll Blader, the Veil Master, the Pirate Zombie
/// and their captain.
const DAY: [i32; 5] = [29176, 29023, 29024, 29027, 29026];
const DIFFICULT: [i32; 5] = [29181, 29182, 29183, 29185, 29184];

fn living(world: &World, npc: i32) -> usize {
    let all = world.npcs_with_id(npc);
    all.iter().filter(|&&o| !is_dead(world, o)).count()
}

fn crew(world: &World, ids: &[i32; 5]) -> [usize; 5] {
    ids.map(|id| living(world, id))
}

/// The raid is in, and Zaken hides in `room` of the fifteen.
fn inside(button: &str, room: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    let gate = npc_here(&mut world, 32713);
    event(&mut world, gate, SCRIPT, button);
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    world.instances.set_var(id, "zakenRoom", i64::from(room));
    assert_eq!(living(&world, 32705), 36);
    (world, rx, id)
}

/// The player lights the candle at this spot.
fn light(world: &mut World, at: (i32, i32, i32)) -> i32 {
    let candle = world
        .npcs_with_id(32705)
        .iter()
        .copied()
        .find(|&c| pos_of(world, c) == Some(at))
        .unwrap();
    set_position(world, PLAYER, at);
    first_talk(world, candle);
    candle
}

fn glow(world: &World, candle: i32) -> i32 {
    world
        .objects
        .get_component::<model::npc::Npc>(&candle)
        .unwrap()
        .display_effect
}

fn has_line(rx: &mut UnboundedReceiver<bytes::Bytes>, line: i32) -> usize {
    let line = line.to_le_bytes();
    drain(rx)
        .iter()
        .filter(|p| p.windows(4).any(|w| w == line))
        .count()
}

/// Room 8 of the middle floor: its corners are the candles 16, 18, 19 and 21.
const CORNERS: [(i32, i32, i32); 4] = [
    (54325, 219095, -3226),
    (55257, 220028, -3226),
    (55257, 218172, -3226),
    (56195, 219095, -3226),
];

#[test]
fn the_candles_lead_to_zaken() {
    for (button, ids, speaks) in [("enter60", DAY, 0), ("enter83", DIFFICULT, 1)] {
        let (mut world, mut rx, id) = inside(button, 7);
        assert_eq!(has_line(&mut rx, ELAPSED_TIME), 1, "the clock");
        // The same corner two floors lower is no corner of his.
        let red = light(&mut world, (54325, 219095, -3498));
        first_talk(&mut world, red);
        pass(&mut world, 1);
        assert_eq!(glow(&world, red), 1);
        assert_eq!(crew(&world, &ids), [0; 5]);
        pass(&mut world, 4);
        assert_eq!(glow(&world, red), 2);
        assert_eq!(crew(&world, &ids), [0, 1, 1, 1, 1]);
        let came = world.npcs_with_id(ids[1])[0];
        let (x, y, z) = pos_of(&world, came).unwrap();
        assert!((x - 55265).abs() < 600 && (y - 219095).abs() < 600 && z == -3498);
        assert_eq!(instance_of(&world, came), id);

        for at in &CORNERS[..3] {
            light(&mut world, *at);
            pass(&mut world, 1);
        }
        pass(&mut world, 10);
        assert_eq!(living(&world, ids[0]), 0, "three are not enough");
        drain(&mut rx);
        let blue = light(&mut world, CORNERS[3]);
        pass(&mut world, 5);
        assert_eq!(glow(&world, blue), 3);
        pass(&mut world, 2);
        assert_eq!(crew(&world, &ids), [1, 2, 1, 2, 2]);
        assert_eq!(has_line(&mut rx, 1800867), speaks, "F234");
        let zaken = world.npcs_with_id(ids[0])[0];
        // He goes for the player at once.
        let (x, y, z) = pos_of(&world, zaken).unwrap();
        assert!((x - 55265).abs() < 600 && (y - 219095).abs() < 600 && z == -3226);
    }
}

/// The last two at once, on his corner room of the top floor.
#[test]
fn zaken_comes_once() {
    let (mut world, _rx, _) = inside("enter83", 14);
    for (x, y) in [
        (56280, 217155),
        (57215, 218079),
        (55257, 218172),
        (56195, 219095),
    ] {
        light(&mut world, (x, y, -2954));
    }
    pass(&mut world, 10);
    assert_eq!(crew(&world, &DIFFICULT), [1, 1, 0, 1, 1], "F234");
}

#[test]
fn his_jewels_go_to_the_quick() {
    for (minutes, jewel) in [(3, 15763), (8, 15764), (13, 15763), (16, 0)] {
        let (mut world, mut rx, id) = inside("enter83", 7);
        let now = world.tick;
        let begun = now as i64 - minutes * 600;
        world.instances.set_var(id, "begun", begun);
        for at in CORNERS {
            light(&mut world, at);
        }
        pass(&mut world, 8);
        let zaken = world.npcs_with_id(29181)[0];
        let (x, y, z) = pos_of(&world, zaken).unwrap();
        for member in RAID {
            set_position(&mut world, member, (x + 50, y, z));
        }
        // Out of reach.
        set_position(&mut world, RAID[3], (x + 3000, y, z));
        world.force_rolls([0; 13]);
        npc_do_die(&mut world, zaken, PLAYER);
        world.clear_forced_rolls();
        for item in [15763, 15764] {
            let owners = RAID
                .iter()
                .filter(|&&m| item_count(&world, m, item) == 1)
                .count();
            assert_eq!(
                owners,
                if item == jewel { 13 } else { 0 },
                "{minutes}: {item}"
            );
        }
        let now = world.now_millis();
        assert!(world.instances.instance_time(PLAYER, 135, now).0.is_some());
        drain(&mut rx);
        pass(&mut world, 301);
        assert!(world.instances.get(id).is_none());
        assert_eq!(instance_of(&world, PLAYER), 0);
        assert_eq!(has_line(&mut rx, ELAPSED_TIME), 1, "the clock goes");
    }
}
