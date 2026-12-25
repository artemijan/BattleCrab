//! Round 19: the big story and raid instances — Nornil's Garden's clones give
//! up the chase once the third door is open; the Tauti tablet and archangel
//! move one step a blow.

use super::mystic_tavern_tests::{TAUTI, into};
use super::nornils_garden_tests::enter;
use super::talking_island_tests::PLAYER;
use super::tauti_tests::{alive, strike};
use super::*;
use crate::game_loop::space::instances;

const NORNIL: &str = "NornilsGarden";
const NORNIL_DOOR_3: i32 = 16200201;

fn chases(world: &mut World, clone: i32) -> bool {
    let script = world.quests.by_name(NORNIL).unwrap();
    let ctx = game_loop::quests::QuestCtx::outside_event(world, 1, PLAYER, script);
    ctx.has_timer("check_agrro", clone, 0)
}

/// `check_agrro` runs only while door 16200201 is shut.
#[test]
fn nornil_clones_stop_looking_once_the_third_door_opens() {
    let (mut world, _rx, id) = enter();
    let clones = instances::spawn_group(&mut world, id, "wave_3");
    let clone = clones
        .into_iter()
        .find(|&c| {
            game_loop::npc::npc_id_of(&world, c).is_some_and(|n| (19299..=19304).contains(&n))
        })
        .expect("a clone in the third hall");
    assert!(chases(&mut world, clone));
    pass(&mut world, 2);
    assert!(chases(&mut world, clone), "still looking, the door shut");

    instances::open_close_door(&mut world, id, NORNIL_DOOR_3, true);
    pass(&mut world, 2);
    assert!(!chases(&mut world, clone), "the door is open");
}

pub(crate) fn script_value(world: &World, npc: i32) -> i32 {
    world
        .objects
        .get_component::<model::npc::Npc>(&npc)
        .map_or(0, |n| n.script_value)
}

/// Java's `break` after each step of the tablet: a blow far below 20 % still
/// moves it only one step.
#[test]
fn the_tauti_tablet_breaks_one_step_a_blow() {
    let (mut world, _all, id) = into(TAUTI);
    instances::spawn_group(&mut world, id, "seal_tmbstone");
    let tombstone = alive(&world, id, 19607)[0];
    for step in 1..=4 {
        // No Arimanes.
        world.force_rolls(vec![9]);
        strike(&mut world, tombstone, 0.1);
        world.clear_forced_rolls();
        assert_eq!(script_value(&world, tombstone), step);
    }
}

/// The archangel's first blow only speaks, even past half.
#[test]
fn the_archangels_first_blow_only_speaks() {
    let (mut world, _all, id) = into(TAUTI);
    world.instances.set_status(id, 9);
    instances::spawn_group(&mut world, id, "seal_arngels");
    let angel = alive(&world, id, 23683)[0];
    strike(&mut world, angel, 0.3);
    assert_eq!(world.instances.status(id), 9);
    assert_eq!(script_value(&world, angel), 1);
    strike(&mut world, angel, 0.3);
    assert_eq!(world.instances.status(id), 10);
}
