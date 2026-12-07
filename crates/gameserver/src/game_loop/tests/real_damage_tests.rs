//! `RealDamage` and `RealDamageResist`, from the Essence branch.

use super::*;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

fn real_damage(power: f64, per: bool) -> Skill {
    Skill {
        id: 9796,
        level: 1,
        effects: vec![SkillEffect::RealDamage { power, per }],
        ..Default::default()
    }
}

fn set_hp(world: &mut World, oid: i32, hp: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    (v.max_hp, v.cur_hp) = (100_000, hp);
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    // Einhasad's Strike.
    assert!(
        skills
            .get(8357, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::RealDamage { power, per: false } if *power == 10000.0
            ))
    );
    // Empire Legendary Cloak Augmentation.
    assert!(
        skills
            .get(28005, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::StatModifier(m)
                    if m.stat == Stat::RealDamageResist && m.mode == StatModifierType::Per
            ))
    );
}

/// `DIFF`: `power − power · (min(REAL_DAMAGE_RESIST, 1.8) − 1)` straight off
/// the HP, and a kill when it empties.
#[test]
fn real_damage_reads_the_resist_and_kills() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    set_hp(&mut world, NPC_OID, 3000.0);
    world.objects.add_components(
        &NPC_OID,
        crate::model::components::stats::StatModifiers::default(),
    );
    set_mul_modifier(&mut world, NPC_OID, Stat::RealDamageResist, 1.5);
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &real_damage(1000.0, false));
    assert_eq!(hp(&world, NPC_OID), 2500.0, "1000 − 1000 · 0.5");

    set_mul_modifier(&mut world, NPC_OID, Stat::RealDamageResist, 3.0);
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &real_damage(1000.0, false));
    assert_eq!(hp(&world, NPC_OID), 2300.0, "the resist caps at 1.8");

    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &real_damage(100_000.0, false));
    assert!(crate::game_loop::helpers::is_dead(&world, NPC_OID));
}

/// `PER`: a share of the current HP, with no level-gap scaling on Salvation;
/// a peaceful NPC is spared.
#[test]
fn real_damage_percent_and_the_peaceful_gate() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    // A level-80 target: Essence would refuse a gap of 6 or more.
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 80, 100, 0, 0);
    set_hp(&mut world, NPC_OID, 4000.0);
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &real_damage(25.0, true));
    assert_eq!(hp(&world, NPC_OID), 3000.0);

    add_test_npc(&mut world, NPC_OID + 1, 30001, "Folk", 20, 200, 0, 0);
    set_hp(&mut world, NPC_OID + 1, 4000.0);
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID + 1, &real_damage(1000.0, false));
    assert_eq!(hp(&world, NPC_OID + 1), 4000.0, "not an Attackable");
}
