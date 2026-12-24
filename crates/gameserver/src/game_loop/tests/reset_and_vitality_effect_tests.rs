//! `ResetInstanceEntry`, `VitalityPointUp` and `VitalityExpRate`, from the
//! Essence branch.

use super::*;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;

fn effects_of(id: i32, level: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, level).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    // Extra Pass: Kamaloka (Hall of the Abyss): eleven Kamaloka templates.
    assert!(effects_of(2589, 1).iter().any(|e| matches!(
        e,
        SkillEffect::ResetInstanceEntry { instance_ids }
            if *instance_ids == [57, 58, 60, 61, 63, 64, 66, 67, 69, 70, 72]
    )));
    // Vitality Replenishing Potion.
    assert!(
        effects_of(2586, 2)
            .iter()
            .any(|e| matches!(e, SkillEffect::VitalityPointUp { value: 20000 }))
    );
    // Vital Stone, level 5: +30 %.
    assert!(effects_of(18568, 5).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::VitalityExpRate && m.mode == StatModifierType::Per && m.amount == 30.0
    )));
}

/// One `"<name> entry has been reset."` per id, the name from
/// `InstanceNames.xml` and `null` for an id it lacks.
#[test]
fn reset_instance_entry_names_each_instance() {
    let (mut world, ..) = combat_test_world();
    world.data.instance_templates =
        crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME).into();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    drain(&mut rx);
    let skill = Skill {
        id: 9792,
        level: 1,
        effects: vec![SkillEffect::ResetInstanceEntry {
            instance_ids: vec![57, 99_999],
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    let lines: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert_eq!(
        lines,
        [
            "Kamaloka (Hall of the Abyss) entry has been reset.",
            "null entry has been reset."
        ]
    );
}

/// The potion adds its points without the gain rate.
#[test]
fn vitality_point_up_fills_the_pool_without_rates() {
    let (mut world, ..) = combat_test_world();
    world.cfg.character.enable_vitality = true;
    world.cfg.rates.rate_vitality_gain = 5.0;
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let points = |w: &World| {
        w.objects
            .get_component::<crate::model::Player>(&PLAYER)
            .unwrap()
            .vitality_points
    };
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 1000;
    let skill = Skill {
        id: 9793,
        level: 1,
        effects: vec![SkillEffect::VitalityPointUp { value: 500 }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(points(&world), 1500);
}

/// F29: a `VITALITY_EXP_RATE` buff scales the configured multiplier rather
/// than replacing it.
#[test]
fn vitality_exp_rate_scales_the_configured_multiplier() {
    let (mut world, ..) = combat_test_world();
    world.cfg.rates.rate_vitality_exp_multiplier = 2.0;
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 1000;
    let bonus = |w: &World| crate::game_loop::character::vitality::vitality_exp_bonus(w, PLAYER);
    assert_eq!(bonus(&world), 2.0);
    set_mul_modifier(&mut world, PLAYER, Stat::VitalityExpRate, 1.3);
    assert!((bonus(&world) - 2.6).abs() < 1e-9);
    // No points, no bonus, buff or not.
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 0;
    assert_eq!(bonus(&world), 1.0);
}
