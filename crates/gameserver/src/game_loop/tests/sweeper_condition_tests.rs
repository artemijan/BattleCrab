//! `OpSweeper` (Sweeper 42's cast condition), from the Essence branch: the
//! condition speaks, the `Sweeper` effect stays silent.

use super::*;
use crate::model::skill::Skill;
use crate::model::skill::condition::SkillCondition;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;
const MOB: i32 = NPC_OID + 9;

#[test]
fn sweeper_carries_op_sweeper() {
    assert!(
        dist::skills()
            .get(42, 1)
            .unwrap()
            .conditions
            .contains(&SkillCondition::OpSweeper)
    );
}

/// Someone else's spoil is refused with "no priority rights", the caster's
/// own passes, a full bag sends both inventory lines, and the effect itself
/// sends nothing and leaves the loot on the corpse.
#[test]
fn op_sweeper_speaks_and_the_sweep_stays_quiet() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let _other = ingame_caster(&mut world, 2, OTHER, 30, 0);
    add_test_npc(&mut world, MOB, 40778, "Monster", 5, 50, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&MOB)
        .unwrap()
        .dead = true;
    {
        let npc = world
            .objects
            .get_component_mut::<model::npc::Npc>(&MOB)
            .unwrap();
        npc.spoiler_object_id = OTHER;
        npc.sweep_items = Some(vec![(57, 1)]);
    }
    let sweeper = Skill {
        id: 42,
        level: 1,
        target_type: TargetType::NpcBody,
        conditions: vec![SkillCondition::OpSweeper],
        effects: vec![SkillEffect::Sweeper],
        ..Default::default()
    };
    let check = |world: &World| {
        refusal_sms(&crate::game_loop::skills::conditions::check_cast(
            world, PLAYER, &sweeper, MOB,
        ))
    };
    assert_eq!(
        check(&world),
        [sm_ids::THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER]
    );

    world
        .objects
        .get_component_mut::<model::npc::Npc>(&MOB)
        .unwrap()
        .spoiler_object_id = PLAYER;
    assert!(
        crate::game_loop::skills::conditions::check_cast(&world, PLAYER, &sweeper, MOB).is_ok()
    );

    // A full bag: no slot for a line the sweeper does not already hold.
    let limit = crate::game_loop::stats::weight::inventory_limit(&world, PLAYER);
    for i in 0..limit {
        give_item(&mut world, PLAYER, 0x5000_0000 + i, 1, 1);
    }
    assert_eq!(
        check(&world),
        [
            sm_ids::YOUR_INVENTORY_IS_FULL,
            sm_ids::WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE,
        ]
    );
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, PLAYER, MOB, &sweeper);
    assert!(
        !has_sm(&drain(&mut rx), sm_ids::YOUR_INVENTORY_IS_FULL),
        "Java's effect is silent"
    );
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&MOB)
            .unwrap()
            .sweep_items
            .is_some(),
        "the loot stays on the corpse"
    );
}
