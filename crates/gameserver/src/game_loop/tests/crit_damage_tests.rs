use super::*;

use data::model::components::stats::StatModifiers;
use data::model::formulas;
use data::model::formulas::physical::CritDamage;
use data::model::movement::Position;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::{Stat, StatQualifier};

/// On a crit the multiplier scales the attack and the flat add lands after the
/// soulshot multiply, inside the ×77 / pDef.
#[test]
fn auto_attack_crit_damage_follows_javas_bracketing() {
    let swing = |critical: bool, crit: CritDamage, soulshot: bool| {
        formulas::physical::calc_auto_attack_damage(
            100.0,
            1.0,
            Position::Front,
            50.0,
            critical,
            crit,
            soulshot,
            1.0,
            false,
            1.0,
            1.0,
            1.0,
            1.0,
        )
    };
    let crit = |mul: f64, add: f64| CritDamage { mul, add };

    assert_eq!(
        swing(false, CritDamage::default(), false),
        swing(false, crit(10.0, 1000.0), false),
        "a non-crit ignores cAtk/cAtkAdd entirely"
    );
    for (stats, soulshot, attack, why) in [
        (CritDamage::default(), false, 200.0, "the plain crit is ×2"),
        (crit(4.0, 0.0), false, 400.0, "cAtk 4 is twice cAtk 2"),
        (
            crit(2.0, 50.0),
            false,
            250.0,
            "cAtkAdd lands inside the ×77",
        ),
        // (100·2·2.01 + 50), not ((100·2 + 50)·2.01).
        (
            crit(2.0, 50.0),
            true,
            452.0,
            "soulshots do not scale cAtkAdd",
        ),
    ] {
        let got = swing(true, stats, soulshot);
        assert!(
            (got - attack * 77.0 / 50.0).abs() < 1e-9,
            "{why}, got {got}"
        );
    }
}

#[test]
fn magic_crit_multiplier_applies_only_on_a_magic_crit() {
    let none = formulas::magic::MagicFailure::None;
    let plain = formulas::magic::calc_magic_dam(100.0, 60.0, 12.0, false, 3.0, 1.0, none, 1.0);
    let base = formulas::magic::calc_magic_dam(100.0, 60.0, 12.0, false, 2.0, 1.0, none, 1.0);
    assert_eq!(plain, base, "a non-crit cast ignores the crit multiplier");

    let crit = formulas::magic::calc_magic_dam(100.0, 60.0, 12.0, true, 3.0, 1.0, none, 1.0);
    assert!(
        (crit - base * 3.0).abs() < 1e-9,
        "a magic crit takes the full multiplier"
    );
}

/// `CriticalDamagePosition` multiplies from 1.0, unlike the additive move-type
/// map.
#[test]
fn position_qualified_stats_multiply_from_one() {
    let mut mods = StatModifiers::default();
    assert_eq!(
        mods.position_value(Stat::CriticalDamage, Position::Back),
        1.0,
        "absent reads as 1.0, not 0.0"
    );

    for (position, amount) in [
        (Position::Front, -30.0),
        (Position::Back, 30.0),
        (Position::Back, 50.0),
    ] {
        model::stat_finalize::apply_modifier(
            &mut mods,
            &StatModifierEffect {
                stat: Stat::CriticalDamage,
                mode: model::stats::StatModifierType::Per,
                amount,
                qualifier: Some(StatQualifier::Position(position)),
                ..Default::default()
            },
        );
    }
    assert!(
        mods.mul.is_empty(),
        "a position-qualified effect must not leak into the plain mul map"
    );
    for (position, want, why) in [
        (Position::Front, 0.7, "-30% → ×0.7"),
        (Position::Back, 1.95, "+30% and +50% → 1.3 · 1.5"),
        (Position::Side, 1.0, "the side is untouched"),
    ] {
        let got = mods.position_value(Stat::CriticalDamage, position);
        assert!((got - want).abs() < 1e-9, "{why}, got {got}");
    }
}

#[test]
fn learned_crit_damage_passive_folds_into_stat_modifiers() {
    const PASSIVE: i32 = 90_193;
    let mut data = GameData::for_test();
    data.skill_data.insert_for_test(Skill {
        id: PASSIVE,
        name: "Test Critical Damage".into(),
        operate_type: OperateType::Passive,
        effects: vec![
            SkillEffect::StatModifier(StatModifierEffect {
                stat: Stat::CriticalDamageAdd,
                amount: 37.0,
                ..Default::default()
            }),
            SkillEffect::StatModifier(StatModifierEffect {
                stat: Stat::CriticalDamage,
                mode: model::stats::StatModifierType::Per,
                amount: 20.0,
                ..Default::default()
            }),
        ],
        ..Default::default()
    });
    let folded = |skills: Vec<(i32, i32, i32)>| {
        let mut chr = dummy_char(4301, "Crit");
        chr.skills = skills;
        let mods = Player::from_char(&data, &chr).stat_modifiers;
        (
            mods.add.get(&Stat::CriticalDamageAdd).copied(),
            mods.mul.get(&Stat::CriticalDamage).copied(),
        )
    };
    assert_eq!(folded(vec![]), (None, None), "no skill: no modifier at all");
    assert_eq!(folded(vec![(PASSIVE, 1, 0)]), (Some(37.0), Some(1.2)));
}

/// A skill crit reads the skill crit-damage stats (attacker's times the
/// target's defence), not `CRITICAL_DAMAGE`.
#[test]
fn a_physical_skill_crit_reads_the_skill_crit_stats_not_the_autoattack_one() {
    use data::model::components::stats::StatModifiers;
    use data::model::stats::Stat;
    let (mut world, ..) = test_world();
    let attacker = 6301;
    let target = 6302;
    let _a = ingame_player_access(&mut world, 1, attacker, 0);
    let _b = ingame_player_access(&mut world, 2, target, 0);

    let base = combat::crit_damage_skill(&world, attacker, target, false);
    assert_eq!(base, 2.0, "Java's `1 + 1 · max(0.2, 2 − 1)` with no stats");

    let mut mods = world
        .objects
        .get_component::<StatModifiers>(&attacker)
        .cloned()
        .expect("modifiers");
    mods.mul.insert(Stat::PhysicalSkillCriticalDamage, 1.5);
    mods.mul.insert(Stat::CriticalDamage, 9.0);
    world.objects.add_components(&attacker, mods);
    assert_eq!(
        combat::crit_damage_skill(&world, attacker, target, false),
        2.5,
        "1 + 1.5 — the skill stat, not CRITICAL_DAMAGE"
    );

    let mut tmods = world
        .objects
        .get_component::<StatModifiers>(&target)
        .cloned()
        .expect("modifiers");
    tmods
        .mul
        .insert(Stat::DefencePhysicalSkillCriticalDamage, 0.5);
    world.objects.add_components(&target, tmods);
    assert_eq!(
        combat::crit_damage_skill(&world, attacker, target, false),
        3.25,
        "…and the target's twin scales the bonus by max(0.2, 2 − 0.5)"
    );

    assert_eq!(
        combat::crit_damage_skill(&world, attacker, target, true),
        2.0,
        "a magic skill is unaffected by the physical-skill stats"
    );
}

#[test]
fn focus_chance_scales_crit_rate_per_position_including_downwards() {
    use data::model::formulas::physical::calc_critical_position_bonus;
    use data::model::movement::Position;

    assert_eq!(calc_critical_position_bonus(Position::Front, 1.0), 1.0);
    assert!((calc_critical_position_bonus(Position::Side, 1.0) - 1.1).abs() < 1e-9);
    assert!((calc_critical_position_bonus(Position::Back, 1.0) - 1.3).abs() < 1e-9);

    // A position value is stored as `amount / 100 + 1`.
    let front = calc_critical_position_bonus(Position::Front, 0.7);
    let side = calc_critical_position_bonus(Position::Side, 1.3);
    let back = calc_critical_position_bonus(Position::Back, 1.6);
    assert!(
        (front - 0.7).abs() < 1e-9,
        "−30 % front is a penalty, not a no-op: {front}"
    );
    assert!((side - 1.43).abs() < 1e-9, "1.1 × 1.3: {side}");
    assert!((back - 2.08).abs() < 1e-9, "1.3 × 1.6: {back}");
}

/// In a blow the position and vulnerability multipliers count half: `(v - 1) /
/// 2 + 1`.
#[test]
fn a_blow_reads_the_crit_damage_stats() {
    use data::model::formulas::physical::BlowCritDamage;

    let blow = |cd: BlowCritDamage| {
        formulas::physical::calc_blow_damage(200.0, 80.0, 60.0, Position::Back, 1.0, false, 1.0, cd)
    };
    let base = blow(BlowCritDamage::default());
    assert!(base > 0.0);

    let buffed = blow(BlowCritDamage {
        mult: 1.5,
        p_atk_add: 0.0,
    });
    assert!(
        (buffed - base * 1.5).abs() < 1e-9,
        "cdMult multiplies the finished damage"
    );

    // `cdPatk` is inside the bracket at ×6, so defence divides it too.
    let with_add = blow(BlowCritDamage {
        mult: 1.0,
        p_atk_add: 10.0,
    });
    assert!(
        (with_add - (base + (77.0 * 6.0 * 10.0 / 60.0))).abs() < 1e-9,
        "cdPatk lands inside the ×77/pDef bracket"
    );
}

#[test]
fn blow_crit_damage_reads_the_stat_maps() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 0, 0, 0);
    let blow = |world: &World| {
        let d = crate::game_loop::combat::blow_crit_damage(world, 3001, NPC_OID, Position::Back);
        (d.mult, d.p_atk_add)
    };
    let assert_close = |got: (f64, f64), want: (f64, f64), why: &str| {
        assert!(
            (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9,
            "{why}: {got:?}, not {want:?}"
        );
    };
    assert_close(blow(&world), (1.0, 0.0), "no stats, no bonus");

    // The plain crit multiplier is not halved.
    set_mul_modifier(&mut world, 3001, Stat::CriticalDamage, 1.4);
    set_add_modifier(&mut world, 3001, Stat::CriticalDamageAdd, 25.0);
    assert_close(blow(&world), (1.4, 25.0), "the attacker's own pair");

    // Position ×1.4 counts as 1.2 and vulnerability ×1.5 as 1.25; a skill crit
    // of ×1.5 makes `calcCritDamage` 2.5, and the target's 5 adds on.
    let mods = world.comp_mut::<StatModifiers>(3001);
    mods.by_position
        .insert((Stat::CriticalDamage, Position::Back), 1.4);
    mods.mul.insert(Stat::PhysicalSkillCriticalDamage, 1.5);
    let mut target = StatModifiers::default();
    target.mul.insert(Stat::DefenceCriticalDamage, 1.5);
    target.add.insert(Stat::DefenceCriticalDamageAdd, 5.0);
    world.objects.add_components(&NPC_OID, target);
    assert_close(
        blow(&world),
        (1.4 * 1.2 * 1.25, 30.0 * 1.25),
        "position, vulnerability and skill crit",
    );
}
