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
/// `distance` 700: one unit inside it dashes; at 700 (`>=`), or with no
/// servitor, nothing moves.
#[test]
fn return_lands_behind_a_servitor_in_range() {
    for (servitor_x, has_servitor, lands) in [
        (500, true, 475),
        (699, true, 674),
        (700, true, 0),
        (500, false, 0),
    ] {
        let mut world = world_with_servitor_at(servitor_x);
        if !has_servitor {
            world.objects.remove_component::<SummonRef>(&PLAYER);
        }
        cast_return(&mut world);
        assert_eq!(
            pos(&world, PLAYER),
            (lands, 0),
            "servitor at {servitor_x}: {has_servitor}"
        );
    }
}
