//! Nornil's Garden, from the Boz Core to the death of Spicula Zero.

use super::ai_others_tests::first_talk;
use super::hunters_guild_tests::{MATE, mate_on};
use super::instance_script_tests::door_open;
use super::talking_island_tests::{PLAYER, event, npc_here, ti_world};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::{npc_do_die, npc_id_of};
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;

const SCRIPT: &str = "NornilsGarden";
const Q10387: &str = "Q10387_SoullessOne";
const ZERO: i32 = 25901;
const DOORS: [i32; 3] = [16200015, 16200016, 16200201];

fn alive(world: &World, ids: std::ops::RangeInclusive<i32>) -> Vec<i32> {
    world
        .instances
        .get(instance_of(world, PLAYER))
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|&o| npc_id_of(world, o).is_some_and(|id| ids.contains(&id)) && !is_dead(world, o))
        .collect()
}

fn clones(world: &World) -> usize {
    alive(world, 19299..=19304).len()
}

fn slay(world: &mut World, ids: std::ops::RangeInclusive<i32>) {
    for npc in alive(world, ids) {
        npc_do_die(world, npc, PLAYER);
    }
}

fn stand_at(world: &mut World, npc: i32) {
    let (x, y, z) = pos_of(world, npc).unwrap();
    game_loop::combat::death::teleport_player(world, PLAYER, x + 100, y, z);
    game_loop::death::handle_appearing(world, 1);
}

fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
    }
}

fn targetable(world: &World, npc: i32) -> bool {
    !world
        .objects
        .get_component::<model::components::player::AdminFlags>(&npc)
        .is_some_and(|f| f.untargetable)
}

/// Into the garden with a mate at step 2 of Soulless One.
fn enter() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut rx) = ti_world(95);
    world.cfg.general.instance_finish_time_min = 5;
    let core = npc_here(&mut world, 33781);
    first_talk(&mut world, core);
    drain(&mut rx);
    event(&mut world, core, SCRIPT, "enterInstance");
    assert!(any_html(&mut rx).contains("not the party leader"));
    mate_on(&mut world, Q10387, 2, 50);
    set_level(&mut world, MATE, 95);
    for player in [PLAYER, MATE] {
        let flags = model::components::player::AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&player, flags);
    }
    event(&mut world, core, SCRIPT, "enterInstance");
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    assert_eq!(instance_of(&world, MATE), id);
    game_loop::death::handle_appearing(&mut world, 1);
    game_loop::death::handle_appearing(&mut world, 2);
    (world, rx, id)
}

#[test]
fn three_halls_and_spicula_zero() {
    let (mut world, mut rx, id) = enter();
    let doors = |world: &World| DOORS.map(|d| door_open(world, id, d));
    assert_eq!(doors(&world), [false; 3]);

    // The first generator: clones once it sees somebody, and again when they
    // are gone, and only then can it be hit.
    let boz = alive(&world, 19298..=19298)[0];
    assert!(!targetable(&world, boz), "F220");
    pass(&mut world, 30);
    assert_eq!(clones(&world), 0);
    stand_at(&mut world, boz);
    quests::dispatch::handle_creature_see_sweep(&mut world);
    pass(&mut world, 4);
    assert_eq!(clones(&world), 5);
    pass(&mut world, 21);
    assert_eq!(clones(&world), 5);
    let clone = alive(&world, 19302..=19302)[0];
    let hate = world
        .objects
        .get_component::<model::npc::AggroList>(&clone)
        .unwrap();
    assert!(hate.0.contains_key(&PLAYER), "they come for the player");
    slay(&mut world, 19299..=19304);
    assert!(!targetable(&world, boz));
    pass(&mut world, 21);
    assert_eq!(clones(&world), 5);
    assert!(targetable(&world, boz));
    npc_do_die(&mut world, boz, PLAYER);
    assert_eq!(doors(&world), [true, false, false]);
    slay(&mut world, 19299..=19304);
    pass(&mut world, 41);
    assert_eq!(clones(&world), 0, "no more of them");

    // The second hall: each of four generators leaves a wave.
    let second: Vec<i32> = alive(&world, 19305..=19305)
        .into_iter()
        .filter(|&o| pos_of(&world, o).unwrap().0 > -116_000)
        .collect();
    assert_eq!(second.len(), 4);
    let mut total = 0;
    for (boz, wave) in second.into_iter().zip([3, 3, 4, 4]) {
        npc_do_die(&mut world, boz, PLAYER);
        total += wave;
        assert_eq!(clones(&world), total);
    }
    pass(&mut world, 16);
    assert!(!doors(&world)[1], "the clones first");
    slay(&mut world, 19299..=19304);
    pass(&mut world, 16);
    assert_eq!(doors(&world), [true, true, false], "F220");
    assert_eq!(clones(&world), 9);
    pass(&mut world, 16);
    assert_eq!(clones(&world), 9, "once");

    // The third.
    slay(&mut world, 19403..=19403);
    pass(&mut world, 11);
    assert!(!doors(&world)[2]);
    slay(&mut world, 19299..=19304);
    pass(&mut world, 11);
    assert_eq!(doors(&world), [true; 3], "F220");

    let zero = alive(&world, ZERO..=ZERO)[0];
    stand_at(&mut world, zero);
    quests::notify_attack(&mut world, PLAYER, zero, ZERO, None, false, 1.0);
    assert_eq!(doors(&world), [true, true, false], "shut in");
    drain(&mut rx);
    let (x, y, z) = pos_of(&world, zero).unwrap();
    game_loop::combat::death::teleport_player(&mut world, MATE, x, y, z);
    npc_do_die(&mut world, zero, PLAYER);
    assert_eq!(quest_cond(&world, MATE, Q10387), Some(3));
    assert!(alive(&world, 19305..=19305).is_empty());
    assert_eq!(clones(&world), 6);
    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 231, now).0.is_some());
    pass(&mut world, 301);
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert!(world.instances.get(id).is_none());
}

/// The skill by the chance and by how hurt he is.
#[test]
fn spicula_zeros_skills() {
    let (mut world, _rx, _) = enter();
    let zero = alive(&world, ZERO..=ZERO)[0];
    stand_at(&mut world, zero);
    for (hp, rolls, skill) in [
        (1.0, vec![0, 0, 0, 0, 0], None),
        (0.9, vec![0], Some(15234)),
        (0.7, vec![15, 29], Some(15235)),
        (0.4, vec![15, 30, 14], Some(15236)),
        (0.2, vec![15, 30, 15, 14], Some(15237)),
        (0.05, vec![15, 30, 15, 15, 29], Some(15238)),
        (0.05, vec![15, 30, 15, 15, 30], None),
    ] {
        let v = world
            .objects
            .get_component_mut::<model::components::stats::Vitals>(&zero)
            .unwrap();
        v.cur_hp = f64::from(v.max_hp) * hp;
        world
            .objects
            .remove_component::<model::components::combat::Casting>(&zero);
        world.force_rolls(rolls);
        quests::notify_attack(&mut world, PLAYER, zero, ZERO, None, false, 1.0);
        world.clear_forced_rolls();
        let cast = world
            .objects
            .get_component::<model::components::combat::Casting>(&zero)
            .map(|c| c.0.skill_id);
        assert_eq!(cast, skill, "at {hp}");
    }
}
