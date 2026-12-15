//! `Synergy` (Sigel Force 1928), from the Essence branch.

use super::*;
use crate::model::components::skills::Buffs;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;

const PLAYER: i32 = 3001;

/// A bare timed buff of `abnormal` — the slot markers Synergy counts.
fn mark(world: &mut World, id: i32, abnormal: &str) {
    let skill = Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: abnormal.into(),
        effects: vec![SkillEffect::Faceoff],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_continuous_effects(world, PLAYER, PLAYER, &skill, None);
}

fn solidarity_level(world: &World) -> Option<i32> {
    world.objects.get_component::<Buffs>(&PLAYER).and_then(|b| {
        b.0.iter()
            .find(|x| x.skill_id == 1955)
            .map(|x| x.skill_level)
    })
}

/// One Synergy pulse, 5 s after the last: Party Solidarity's own 5 s reuse
/// has run out by then, as it has between real ticks.
fn tick(world: &mut World) {
    world.tick += 50;
    let chain = effects::damage::tick_chain(&*world, PLAYER, 1928);
    effects::handle_dam_over_time_tick(world, PLAYER, PLAYER, 1928, 1, chain);
}

#[test]
fn sigel_force_parses() {
    assert!(dist::skills().get(1928, 1).unwrap().effects.iter().any(|e| matches!(
        e,
        SkillEffect::Synergy {
            party_buff_skill_id: 1955,
            min_slot: 2,
            skill_level_scale_to: 3,
            ticks: 5,
            required_slots,
            optional_slots,
        } if *required_slots == ["SYNERGY_SIGEL", "SYNERGY_EOLH"] && optional_slots.len() == 7
    )));
}

/// Both required slots and two optional ones cast Party Solidarity at level
/// 1; a third optional one swaps it out on the next tick and in at level 2
/// on the one after; with the required Eolh gone nothing changes.
#[test]
fn sigel_force_casts_solidarity_by_slot_count() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    for id in [1928, 1955] {
        for level in 1..=3 {
            if let Some(s) = dist::skills().get(id, level) {
                world.data.skill_data.insert_for_test(s.clone());
            }
        }
    }
    let sigel = dist::skills().get(1928, 1).unwrap().clone();
    effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &sigel, None);
    mark(&mut world, 9804, "SYNERGY_EOLH");
    mark(&mut world, 9805, "SYNERGY_FEOH");

    tick(&mut world);
    assert_eq!(
        solidarity_level(&world),
        None,
        "one optional slot is below minSlot"
    );

    mark(&mut world, 9806, "SYNERGY_TIR");
    tick(&mut world);
    assert_eq!(solidarity_level(&world), Some(1));

    mark(&mut world, 9807, "SYNERGY_WYNN");
    tick(&mut world);
    assert_eq!(
        solidarity_level(&world),
        None,
        "the level-1 buff is stopped first"
    );
    tick(&mut world);
    assert_eq!(solidarity_level(&world), Some(2));

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, PLAYER, |_, b| {
        b.skill_id == 9804
    });
    tick(&mut world);
    assert_eq!(
        solidarity_level(&world),
        Some(2),
        "no Eolh: nothing happens"
    );
}
