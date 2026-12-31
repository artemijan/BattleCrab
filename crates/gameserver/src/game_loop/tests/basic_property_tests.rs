use super::*;
use crate::game_loop;
use crate::game_loop::stats::basic_property::{
    RESIST_DURATION_TICKS, has_resist, increase_resist_level, resist_bonus, resist_level,
};
use data::model::formulas::land_rate::LandRateBounds;
use data::model::skill::BasicProperty;

const MOB: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID + 7701;
const PLAYER: i32 = 5801;

fn world_with_mob() -> World {
    let (mut world, ..) = test_world();
    // The mob must be spawned into the ECS: `add_components` on an unregistered
    // id silently does nothing.
    add_test_npc(&mut world, MOB, 20001, "Monster", 50, 0, 0, 0);
    world
}

/// A level of 0 is a hard immunity: this bonus multiplies after the rate's
/// min/max clamp.
#[test]
fn the_resist_ladder_is_1_0_6_0_3_then_immune() {
    let mut world = world_with_mob();

    assert_eq!(resist_bonus(&world, MOB, BasicProperty::Physical), 1.0);
    for (expected_level, expected_bonus) in [(1, 0.6), (2, 0.3), (3, 0.0), (4, 0.0)] {
        increase_resist_level(&mut world, MOB, BasicProperty::Physical);
        assert_eq!(
            resist_level(&world, MOB, BasicProperty::Physical),
            expected_level
        );
        assert_eq!(
            resist_bonus(&world, MOB, BasicProperty::Physical),
            expected_bonus,
            "resist level {expected_level}"
        );
    }

    assert_eq!(resist_bonus(&world, MOB, BasicProperty::Magic), 1.0);
    increase_resist_level(&mut world, MOB, BasicProperty::None);
    assert_eq!(resist_bonus(&world, MOB, BasicProperty::None), 1.0);
}

#[test]
fn the_chain_decays_fifteen_seconds_after_the_last_landed_debuff() {
    let mut world = world_with_mob();
    increase_resist_level(&mut world, MOB, BasicProperty::Physical);
    increase_resist_level(&mut world, MOB, BasicProperty::Physical);
    assert_eq!(resist_level(&world, MOB, BasicProperty::Physical), 2);

    world.tick += RESIST_DURATION_TICKS;
    assert_eq!(resist_level(&world, MOB, BasicProperty::Physical), 2);
    world.tick += 1;
    assert_eq!(resist_level(&world, MOB, BasicProperty::Physical), 0);
    assert_eq!(resist_bonus(&world, MOB, BasicProperty::Physical), 1.0);

    increase_resist_level(&mut world, MOB, BasicProperty::Physical);
    assert_eq!(resist_level(&world, MOB, BasicProperty::Physical), 1);
}

/// Mobs always build resistance; players only in awakened classes (148+), so
/// `PvP` chain-CC is unaffected.
#[test]
fn mobs_accrue_resistance_and_players_do_not() {
    let mut world = world_with_mob();
    let _rx = ingame_player_access(&mut world, 1, PLAYER, 0);

    assert!(has_resist(&world, MOB), "every Creature has it by default");
    assert!(
        !has_resist(&world, PLAYER),
        "a class below awakening is not in SIXTH_CLASS_GROUP, so it does not accrue"
    );

    for _ in 0..4 {
        increase_resist_level(&mut world, MOB, BasicProperty::Physical);
        increase_resist_level(&mut world, PLAYER, BasicProperty::Physical);
    }
    assert_eq!(
        resist_bonus(&world, MOB, BasicProperty::Physical),
        0.0,
        "the mob is immune to a fourth stun"
    );
    assert_eq!(
        resist_bonus(&world, PLAYER, BasicProperty::Physical),
        1.0,
        "the player takes the fourth stun at full rate"
    );
}

/// The abnormal resist is subtracted before the min/max clamp and the
/// basic-property bonus is multiplied after it, so a floored rate can still
/// reach 0.
#[test]
fn the_two_basic_property_terms_enter_the_formula_at_different_points() {
    use data::model::formulas::land_rate::calc_effect_land_rate;

    // (magicLevel - targetLevel + 3) * lvlBonusRate + activateRate + 30 = 80
    // here, inside the 10-90 clamp.
    let rate = |stat_term, chain| {
        let no_ranges = LandRateBounds::default();
        calc_effect_land_rate(40, 50, 0, 40, 1.0, 1.0, 1.0, stat_term, chain, no_ranges)
    };
    for (stat_term, chain, expected, why) in [
        (0.0, 1.0, 80.0, "un-clamped baseMod"),
        (20.0, 1.0, 60.0, "80 − 20"),
        (75.0, 1.0, 10.0, "floored at 10"),
        (0.0, 0.6, 48.0, "80 × 0.6"),
        (0.0, 0.3, 24.0, "80 × 0.3"),
    ] {
        let got = rate(stat_term, chain);
        assert!((got - expected).abs() < 1e-9, "{why}: {got}");
    }
    assert_eq!(rate(0.0, 0.0), 0.0, "a level-3 chain is a hard 0");

    // (40 - 90 + 3) * 2 + 80 = -14 is clamped up to 10, and the chain must
    // still take it to 0.
    let floored = calc_effect_land_rate(
        40,
        50,
        2,
        90,
        1.0,
        1.0,
        1.0,
        0.0,
        1.0,
        LandRateBounds::default(),
    );
    assert!((floored - 10.0).abs() < 1e-9, "floored at 10: {floored}");
    assert_eq!(
        calc_effect_land_rate(
            40,
            50,
            2,
            90,
            1.0,
            1.0,
            1.0,
            0.0,
            0.0,
            LandRateBounds::default()
        ),
        0.0,
        "…and the chain still takes it to 0"
    );
}

/// Only a landed stun builds resistance; the rate is 80, then 80 * 0.6 = 48.
#[test]
fn a_landed_stun_accrues_and_a_resisted_one_does_not() {
    use data::model::skill::effects::SkillEffect;
    let mut world = world_with_mob();
    let _rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    let stun = Skill {
        id: 90_100,
        name: "Test Stun".into(),
        target_type: TargetType::Enemy,
        is_continuous: true,
        is_debuff: true,
        activate_rate: 50,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: "STUN".into(),
        basic_property: BasicProperty::Physical,
        effects: vec![SkillEffect::BlockActions {
            allowed_skills: Vec::new(),
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(stun.clone());

    for (roll, level, bonus, why) in [
        (80, 0, 1.0, "resisted: no resistance is built"),
        (79, 1, 0.6, "landed: one level"),
        (48, 1, 0.6, "resisted at the lowered rate"),
        (47, 2, 0.3, "landed again: the second level"),
    ] {
        world.clear_forced_rolls();
        world.force_rolls([roll; 16]);
        effects::apply_skill_effects(&mut world, PLAYER, MOB, &stun);
        assert_eq!(
            resist_level(&world, MOB, BasicProperty::Physical),
            level,
            "{why}"
        );
        assert_eq!(
            resist_bonus(&world, MOB, BasicProperty::Physical),
            bonus,
            "{why}"
        );
    }
}
