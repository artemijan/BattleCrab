//! `TeleportToSummon` (Return, 11775), from the Essence branch: the caster
//! dashes behind its first servitor, within `distance`.

use super::*;
use data::model::components::summons::SummonRef;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::OperateType;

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
    let skill = Skill {
        id: 9823,
        level: 1,
        operate_type: OperateType::Active,
        effects: vec![SkillEffect::TeleportToSummon {
            max_distance: 700.0,
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(world, PLAYER, PLAYER, &skill);
}

/// The servitor faces heading 0, so "behind" it is 25 units back along x.
#[test]
fn return_lands_behind_the_servitor() {
    let mut world = world_with_servitor_at(500);
    cast_return(&mut world);
    assert_eq!(at(&world), (475, 0));
}

/// `distance` 700: one unit inside it dashes; at 700 (`>=`) nothing moves.
#[test]
fn return_refuses_a_servitor_out_of_range() {
    let mut world = world_with_servitor_at(699);
    cast_return(&mut world);
    assert_eq!(at(&world), (674, 0));

    let mut world = world_with_servitor_at(700);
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
