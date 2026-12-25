//! `MagicalDamageByAbnormal` and `TriggerSkill`, from the Essence branch.

use super::*;
use crate::model::components::stats::Vitals;
use crate::model::skill::Skill;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::target::{OperateType, TargetType};

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    for id in [1439, 5522] {
        assert!(
            skills.get(id, 1).unwrap().effects.iter().any(
                |e| matches!(e, SkillEffect::MagicalDamageByAbnormal { power } if *power > 0.0)
            ),
            "{id}"
        );
    }
    // Arcana's Call: Lord of Arcana on the caster.
    assert!(
        skills
            .get(11387, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::TriggerSkill {
                    skill: (11388, 1),
                    target_type: TargetType::Self_,
                    adjust_level: false
                }
            ))
    );
}

fn timed_buff(id: i32, bad: bool) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        is_debuff: bad,
        abnormal_time: 600,
        abnormal_type: format!("TEST_{id}"),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect::default())],
        ..Default::default()
    }
}

/// The damage a `MagicalDamageByAbnormal` hit does to `OTHER` carrying
/// `good` buffs and one debuff, on fixed rolls.
fn hit(good: i32) -> f64 {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let _b = ingame_caster(&mut world, 2, OTHER, 50, 0);
    for (i, bad) in (0..good).map(|i| (i, false)).chain([(99, true)]) {
        let b = timed_buff(9770 + i, bad);
        world.data.skill_data.insert_for_test(b.clone());
        effects::apply_continuous_effects(&mut world, PLAYER, OTHER, &b, None);
    }
    // After the buffs: their landing recomputes the max vitals.
    {
        let v = world.objects.get_component_mut::<Vitals>(&OTHER).unwrap();
        (v.max_hp, v.cur_hp) = (10_000_000, 10_000_000.0);
    }
    // No CP to soak part of the hit.
    world
        .objects
        .get_component_mut::<crate::model::components::stats::PlayerVitals>(&OTHER)
        .unwrap()
        .cur_cp = 0.0;
    let nuke = Skill {
        id: 9769,
        level: 1,
        magic_type: 1,
        effect_point: -100,
        effects: vec![SkillEffect::MagicalDamageByAbnormal { power: 100.0 }],
        ..Default::default()
    };
    world.force_rolls([0; 16]);
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &nuke);
    10_000_000.0
        - world
            .objects
            .get_component::<Vitals>(&OTHER)
            .unwrap()
            .cur_hp
}

/// Each good buff adds 0.3 to the `(n · 0.3 + 1.3) / 4` multiplier; a
/// debuff counts for nothing.
#[test]
fn magical_damage_by_abnormal_grows_with_the_targets_buffs() {
    let (none, two) = (hit(0), hit(2));
    assert!(none > 0.0);
    let ratio = two / none;
    assert!((ratio - 1.9 / 1.3).abs() < 0.01, "{ratio}");
}

/// Arcana's Call's shape: a player's `TriggerSkill` casts the skill on the
/// effected; an NPC's does nothing.
#[test]
fn trigger_skill_casts_for_a_player_only() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let called = timed_buff(9781, false);
    world.data.skill_data.insert_for_test(called);
    let carrier = Skill {
        id: 9780,
        level: 1,
        effects: vec![SkillEffect::TriggerSkill {
            skill: (9781, 1),
            target_type: TargetType::Self_,
            adjust_level: false,
        }],
        ..Default::default()
    };
    let has = |w: &World, oid| crate::game_loop::skills::abnormal::has_buff(w, oid, 9781);
    effects::apply_skill_effects(&mut world, NPC_OID, NPC_OID, &carrier);
    assert!(!has(&world, NPC_OID));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &carrier);
    assert!(has(&world, PLAYER));
}
