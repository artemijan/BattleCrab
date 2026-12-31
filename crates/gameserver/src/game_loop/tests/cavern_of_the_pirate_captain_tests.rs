use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{PLAYER, RAID, appear, npc_here, open_chat, raid};
use commons::number::ToNumber;

const SCRIPT: &str = "CavernOfThePirateCaptain";
const ELAPSED_TIME: i32 = 1_911_119;
/// In order: Zaken, Doll Blader, Veil Master, Pirate Zombie and their captain.
const DAY: [i32; 5] = [29176, 29023, 29024, 29027, 29026];
const DIFFICULT: [i32; 5] = [29181, 29182, 29183, 29185, 29184];

fn crew(world: &World, ids: &[i32; 5]) -> [usize; 5] {
    ids.map(|id| living(world, id).len())
}

fn inside(button: &str, room: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    let gate = npc_here(&mut world, 32713);
    event(&mut world, gate, SCRIPT, button);
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    world.instances.set_var(id, "zakenRoom", i64::from(room));
    assert_eq!(living(&world, 32705).len(), 36);
    (world, rx, id)
}

fn light(world: &mut World, at: (i32, i32, i32)) -> i32 {
    let candle = world
        .npcs_with_id(32705)
        .iter()
        .copied()
        .find(|&c| pos_of(world, c) == Some(at))
        .unwrap();
    set_position(world, PLAYER, at);
    open_chat(world, candle);
    candle
}

fn glow(world: &World, candle: i32) -> i32 {
    world.comp::<model::npc::Npc>(candle).display_effect
}

fn count_line(rx: &mut UnboundedReceiver<bytes::Bytes>, line: i32) -> usize {
    let line = line.to_le_bytes();
    drain(rx)
        .iter()
        .filter(|p| p.windows(4).any(|w| w == line))
        .count()
}

const CORNERS: [(i32, i32, i32); 4] = [
    (54325, 219_095, -3226),
    (55257, 220_028, -3226),
    (55257, 218_172, -3226),
    (56195, 219_095, -3226),
];

#[test]
fn the_candles_lead_to_zaken() {
    for (button, ids, speaks) in [("enter60", DAY, 0), ("enter83", DIFFICULT, 1)] {
        let (mut world, mut rx, id) = inside(button, 7);
        assert_eq!(count_line(&mut rx, ELAPSED_TIME), 1, "the clock");
        let red = light(&mut world, (54325, 219_095, -3498));
        open_chat(&mut world, red);
        pass(&mut world, 1);
        assert_eq!(glow(&world, red), 1);
        assert_eq!(crew(&world, &ids), [0; 5]);
        pass(&mut world, 4);
        assert_eq!(glow(&world, red), 2);
        assert_eq!(crew(&world, &ids), [0, 1, 1, 1, 1]);
        let came = world.npcs_with_id(ids[1])[0];
        let (x, y, z) = pos_of(&world, came).unwrap();
        assert!((x - 55265).abs() < 600 && (y - 219_095).abs() < 600 && z == -3498);
        assert_eq!(instance_of(&world, came), id);

        for at in &CORNERS[..3] {
            light(&mut world, *at);
            pass(&mut world, 1);
        }
        pass(&mut world, 10);
        assert_eq!(living(&world, ids[0]).len(), 0, "three are not enough");
        drain(&mut rx);
        let blue = light(&mut world, CORNERS[3]);
        pass(&mut world, 5);
        assert_eq!(glow(&world, blue), 3);
        pass(&mut world, 2);
        assert_eq!(crew(&world, &ids), [1, 2, 1, 2, 2]);
        assert_eq!(count_line(&mut rx, 1_800_867), speaks, "F234");
        let zaken = world.npcs_with_id(ids[0])[0];
        let (x, y, z) = pos_of(&world, zaken).unwrap();
        assert!((x - 55265).abs() < 600 && (y - 219_095).abs() < 600 && z == -3226);
    }
}

#[test]
fn zaken_comes_once() {
    let (mut world, _rx, _) = inside("enter83", 14);
    for (x, y) in [
        (56280, 217_155),
        (57215, 218_079),
        (55257, 218_172),
        (56195, 219_095),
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
        let begun = now.to_i64() - minutes * 600;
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
        assert_eq!(count_line(&mut rx, ELAPSED_TIME), 1, "the clock goes");
    }
}
