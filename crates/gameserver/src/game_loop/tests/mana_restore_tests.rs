use super::*;
use commons::number::ToNumber;

use data::model::components::stats::StatModifiers;
use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

use crate::game_loop::skills::effects::recharge_level_penalty;

const CASTER: i32 = 6001;
const TARGET: i32 = 6002;
const CID: u32 = 1;
const TCID: u32 = 2;

fn empty_mp(world: &mut World, oid: i32) {
    world.vitals_mut(oid).cur_mp = 0.0;
}

/// The level-5 fixture's ~50 MP would clamp both sides of the penalty
/// comparison at max and make them look equal.
fn roomy_mp(world: &mut World, oid: i32) {
    world.vitals_mut(oid).max_mp = 1000;
    empty_mp(world, oid);
}

/// No penalty up to a 5-level gap, then 10 % less per level, and nothing from
/// 15 up.
#[test]
fn recharge_level_penalty_matches_javas_ladder() {
    for diff in [-10, 0, 5] {
        assert_eq!(
            recharge_level_penalty(30 + diff, 30),
            1.0,
            "gap {diff} is unpenalised"
        );
    }
    for (diff, expected) in [
        (6, 0.9),
        (7, 0.8),
        (8, 0.7),
        (9, 0.6),
        (10, 0.5),
        (11, 0.4),
        (12, 0.3),
        (13, 0.2),
        (14, 0.1),
    ] {
        let got = recharge_level_penalty(30 + diff, 30);
        assert!(
            (got - expected).abs() < 1e-9,
            "gap {diff} → {expected}, got {got}"
        );
    }
    for diff in [15, 16, 40] {
        assert_eq!(
            recharge_level_penalty(30 + diff, 30),
            0.0,
            "gap {diff} restores nothing"
        );
    }
}

fn recharged_by(world: &mut World, skill: (i32, i32)) -> f64 {
    roomy_mp(world, TARGET);
    let recharge = vec![SkillEffect::ManaHealByLevel { power: 100.0 }];
    land_effects(world, CASTER, skill, recharge, TargetType::Target, TARGET);
    mp_of(world, TARGET)
}

#[test]
fn a_high_level_target_is_recharged_less() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, TCID, TARGET, 0, 0);

    let unpenalised = recharged_by(&mut world, (9700, 5));
    assert!(unpenalised > 0.0, "sanity: the recharge lands");

    let penalised = recharged_by(&mut world, (9701, 5 - 10));
    assert!(
        (penalised - unpenalised * 0.5).abs() < 1e-6,
        "a 10-level gap halves it: {unpenalised} -> {penalised}"
    );

    assert_eq!(
        recharged_by(&mut world, (9702, 5 - 20)),
        0.0,
        "a 20-level gap restores nothing"
    );
}

#[test]
fn restore_never_overheals() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let max_mp = f64::from(world.vitals(CASTER).max_mp);

    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .cur_mp = max_mp - 5.0;
    land_effects(
        &mut world,
        CASTER,
        (9710, 1),
        vec![SkillEffect::ManaHeal { power: 10_000.0 }],
        TargetType::Target,
        CASTER,
    );
    assert_eq!(mp_of(&world, CASTER), max_mp, "clamped exactly to full");
}

#[test]
fn mp_block_refuses_a_restore() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    empty_mp(&mut world, CASTER);

    give_flag_buff(&mut world, CASTER, 1418, effect_flag::MP_BLOCK);

    land_effects(
        &mut world,
        CASTER,
        (9711, 1),
        vec![SkillEffect::ManaHeal { power: 500.0 }],
        TargetType::Target,
        CASTER,
    );
    assert_eq!(
        mp_of(&world, CASTER),
        0.0,
        "MP_BLOCK blocks restoration, not just drain"
    );
}

#[test]
fn a_dead_target_is_not_recharged() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, TCID, TARGET, 0, 0);
    empty_mp(&mut world, TARGET);
    world.vitals_mut(TARGET).dead = true;

    land_effects(
        &mut world,
        CASTER,
        (9712, 1),
        vec![SkillEffect::ManaHeal { power: 500.0 }],
        TargetType::Target,
        TARGET,
    );
    assert_eq!(mp_of(&world, TARGET), 0.0, "the dead are not recharged");
}

#[test]
fn mana_charge_adds_to_the_recharged_amount() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, TCID, TARGET, 0, 0);

    empty_mp(&mut world, TARGET);
    land_effects(
        &mut world,
        CASTER,
        (9713, 1),
        vec![SkillEffect::ManaHeal { power: 20.0 }],
        TargetType::Target,
        TARGET,
    );
    let bare = mp_of(&world, TARGET);

    set_add_modifier(&mut world, TARGET, Stat::ManaCharge, 22.0);
    empty_mp(&mut world, TARGET);
    land_effects(
        &mut world,
        CASTER,
        (9714, 1),
        vec![SkillEffect::ManaHeal { power: 20.0 }],
        TargetType::Target,
        TARGET,
    );
    assert!(
        (mp_of(&world, TARGET) - bare - 22.0).abs() < 1e-9,
        "+22 flat: {bare} -> {}",
        mp_of(&world, TARGET)
    );

    world
        .objects
        .get_component_mut::<StatModifiers>(&TARGET)
        .unwrap()
        .add
        .clear();
    set_add_modifier(&mut world, CASTER, Stat::ManaCharge, 22.0);
    empty_mp(&mut world, TARGET);
    land_effects(
        &mut world,
        CASTER,
        (9715, 1),
        vec![SkillEffect::ManaHeal { power: 20.0 }],
        TargetType::Target,
        TARGET,
    );
    assert!(
        (mp_of(&world, TARGET) - bare).abs() < 1e-9,
        "the caster's own MANA_CHARGE is irrelevant"
    );
}

#[test]
fn percent_restores_scale_off_max_mp() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let max_mp = f64::from(world.vitals(CASTER).max_mp);

    empty_mp(&mut world, CASTER);
    land_effects(
        &mut world,
        CASTER,
        (9720, 1),
        vec![SkillEffect::ManaHealPercent { power: 25.0 }],
        TargetType::Target,
        CASTER,
    );
    assert!(
        (mp_of(&world, CASTER) - max_mp * 0.25).abs() < 1e-9,
        "25% of max"
    );

    empty_mp(&mut world, CASTER);
    land_effects(
        &mut world,
        CASTER,
        (9721, 1),
        vec![SkillEffect::MpRestore {
            amount: 50.0,
            percent: true,
        }],
        TargetType::Target,
        CASTER,
    );
    // The percent restore is integer arithmetic.
    assert!(
        (mp_of(&world, CASTER) - f64::from(max_mp.to_i32() * 50 / 100)).abs() < 1e-9,
        "Mp PER is also a share of max, truncated"
    );

    empty_mp(&mut world, CASTER);
    land_effects(
        &mut world,
        CASTER,
        (9722, 1),
        vec![SkillEffect::MpRestore {
            amount: 7.0,
            percent: false,
        }],
        TargetType::Target,
        CASTER,
    );
    assert!(
        (mp_of(&world, CASTER) - 7.0).abs() < 1e-9,
        "Mp DIFF is flat"
    );
}
