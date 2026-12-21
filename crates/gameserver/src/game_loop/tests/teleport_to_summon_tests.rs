//! `TeleportToSummon` (Return, 11775), from the Essence branch: the caster
//! dashes behind its first servitor, within `distance`.

use super::*;
use crate::model::components::summons::SummonRef;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;

fn world_with_servitor_at(x: i32) -> World {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, x, 0, 0);
    world.objects.add_components(
        &PLAYER,
        SummonRef {
            servitors: vec![NPC_OID],
            pet: None,
        },
    );
    world
}

fn at(world: &World) -> (i32, i32) {
    let p = crate::game_loop::space::position::maybe_position(world, PLAYER).unwrap();
    (p.x, p.y)
}

fn cast_return(world: &mut World) {
    let skill = dist::skills().get(11775, 1).unwrap().clone();
    effects::apply_skill_effects(world, PLAYER, PLAYER, &skill);
}

#[test]
fn return_parses_with_its_range() {
    assert!(dist::skills().get(11775, 1).unwrap().effects.iter().any(
        |e| matches!(e, SkillEffect::TeleportToSummon { max_distance } if *max_distance == 1000.0)
    ));
}

/// The servitor faces heading 0, so "behind" it is 25 units back along x.
#[test]
fn return_lands_behind_the_servitor() {
    let mut world = world_with_servitor_at(500);
    cast_return(&mut world);
    assert_eq!(at(&world), (475, 0));
}

/// `distance` 1000: at 1000 or beyond (`>=`), nothing moves.
#[test]
fn return_refuses_a_servitor_out_of_range() {
    let mut world = world_with_servitor_at(1000);
    cast_return(&mut world);
    assert_eq!(at(&world), (0, 0));
}

#[test]
fn return_without_a_servitor_does_nothing() {
    let mut world = world_with_servitor_at(500);
    world.objects.remove_component::<SummonRef>(&PLAYER);
    cast_return(&mut world);
    assert_eq!(at(&world), (0, 0));
}
