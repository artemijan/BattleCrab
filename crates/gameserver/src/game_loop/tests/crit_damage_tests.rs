//! Critical-damage stats (G19).
//!
//! `CriticalDamage`/`CriticalDamageAdd` were parsed into `StatModifiers` and
//! then read by **nobody** — all three damage formulas hard-coded a ×2 crit.
//! So Death Whisper 1242, Focus Attack 317, Vicious Stance 312, Frenzy 176,
//! Dance of Fire 274 and 13 other learnable skills were completely inert.
//! Found by scanning for `Stat` variants with no consumer, the check the
//! previous slice's post-mortem called for.

use super::*;

use data::model::components::stats::StatModifiers;
use data::model::formulas;
use data::model::formulas::physical::CritDamage;
use data::model::movement::Position;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::{Stat, StatQualifier};

// ---------------------------------------------------------------------------
// The formula itself
// ---------------------------------------------------------------------------

/// A non-crit swing must not read the crit stats at all — otherwise every
/// crit-damage buff would silently become a flat damage buff.
#[test]
fn crit_stats_do_not_touch_a_normal_hit() {
    let huge = CritDamage {
        mul: 10.0,
        add: 1000.0,
    };
    let plain = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        false,
        CritDamage::default(),
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    let with_stats = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        false,
        huge,
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    assert_eq!(
        plain, with_stats,
        "a non-crit ignores cAtk/cAtkAdd entirely"
    );
}

/// The multiplier scales the crit, and the flat add lands **after** the
/// soulshot multiply and **inside** the ×77 / ÷pDef — Java's bracketing, which
/// is what makes `cAtkAdd` worth far more than its face value.
#[test]
fn crit_multiplier_and_flat_add_follow_javas_bracketing() {
    // pAtk 100, no prox bonus, pDef 50 → base attack term is 100.
    let doubled = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        true,
        CritDamage { mul: 4.0, add: 0.0 },
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    let default_crit = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        true,
        CritDamage::default(),
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    assert!(
        (doubled - default_crit * 2.0).abs() < 1e-9,
        "cAtk 4 is twice cAtk 2"
    );

    // cAtkAdd = 50 → attack becomes (100*2 + 50) = 250, ×77 / 50.
    let with_add = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        true,
        CritDamage {
            mul: 2.0,
            add: 50.0,
        },
        false,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    assert!(
        (with_add - (250.0 * 77.0 / 50.0)).abs() < 1e-9,
        "cAtkAdd lands inside the ×77, got {with_add}"
    );

    // With soulshots the add is applied *after* the ss multiply, so it is
    // NOT scaled: (100·2·2.01 + 50) rather than ((100·2 + 50)·2.01).
    let ss = formulas::physical::calc_auto_attack_damage(
        100.0,
        1.0,
        Position::Front,
        50.0,
        true,
        CritDamage {
            mul: 2.0,
            add: 50.0,
        },
        true,
        1.0,
        false,
        1.0,
        1.0,
        1.0,
        1.0,
    );
    assert!(
        (ss - (452.0 * 77.0 / 50.0)).abs() < 1e-9,
        "soulshots do not scale cAtkAdd, got {ss}"
    );
}

/// The magic branch takes its own multiplier (`MAGIC_CRITICAL_DAMAGE`), and
/// only when the cast actually crit.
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

// ---------------------------------------------------------------------------
// Stat plumbing
// ---------------------------------------------------------------------------

/// `CriticalDamagePosition` is **multiplicative with identity 1.0**, unlike the
/// additive move-type map — mixing the two up would make an unqualified stat
/// read as a ×0 (or a missing one as +1). A negative amount is a penalty on its
/// own side (Focus Death's shape: worse head-on, better from behind).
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

/// End to end through the passive path: a player who has learned a
/// critical-damage passive carries it in `StatModifiers`, which is what
/// `crit_damage_auto` reads. A `DIFF` amount goes to the flat map as it is, a
/// `PER` one to the multipliers.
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

/// G34 S4 sub-slice 2 — `Formulas.calcCritDamage` reads the **skill** crit
/// stats when a skill is involved, not `CRITICAL_DAMAGE`. The port's physical
/// branch was a flat `2.0`, i.e. both its stats pinned at identity, so Heroic
/// Berserker (396) — the learnable `PhysicalSkillCriticalDamage` source — did
/// nothing.
///
/// Both sides are asserted: Java multiplies the attacker's stat by the
/// *target's* defence twin, so wiring only the attacker half looks right until
/// someone equips the defence.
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
    // The autoattack stat must NOT be read on this path — set it to something
    // conspicuous to prove the branch picks the skill stat.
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

    // The magic branch is unchanged and still reads its own pair.
    assert_eq!(
        combat::crit_damage_skill(&world, attacker, target, true),
        2.0,
        "a magic skill is unaffected by the physical-skill stats"
    );
}

/// G34 S4 sub-slice 7 — `CriticalRatePositionBonus` (Focus Chance 356), the
/// crit-*rate* twin of `CriticalDamagePosition`.
///
/// Focus Chance is the one skill on this dist that declares **all three**
/// positions — −30 % front, +30 % side, +60 % back — so it rewards a rogue who
/// circles and *punishes* one who stands in front. Dropping the front term
/// would read as a pure buff and pass any back-attack-only test.
#[test]
fn focus_chance_scales_crit_rate_per_position_including_downwards() {
    use data::model::formulas::physical::calc_critical_position_bonus;
    use data::model::movement::Position;

    // Unbuffed: Java's flat 1.0 / 1.1 / 1.3.
    assert_eq!(calc_critical_position_bonus(Position::Front, 1.0), 1.0);
    assert!((calc_critical_position_bonus(Position::Side, 1.0) - 1.1).abs() < 1e-9);
    assert!((calc_critical_position_bonus(Position::Back, 1.0) - 1.3).abs() < 1e-9);

    // Focus Chance's own numbers, as `mergePositionTypeValue` stores them
    // (`(amount / 100) + 1`).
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

// ---------------------------------------------------------------------------
// The blow formula's own crit block (formula-parity pass)
// ---------------------------------------------------------------------------

/// **A dagger's blow scales with the same crit-damage stats a swing does** —
/// `calcBlowDamage`'s `cdMult`, which the port had been leaving at 1. Death
/// Whisper on a Backstab did nothing before this.
///
/// The shape is Java's and worth spelling out: the position and vulnerability
/// multipliers count **half** (`((v−1)/2)+1`), so a ×1.4 position bonus moves
/// the damage by 20 %, not 40 %.
#[test]
fn a_blow_reads_the_crit_damage_stats() {
    use data::model::formulas::physical::BlowCritDamage;

    let blow = |cd: BlowCritDamage| {
        formulas::physical::calc_blow_damage(200.0, 80.0, 60.0, Position::Back, 1.0, false, 1.0, cd)
    };
    let base = blow(BlowCritDamage::default());
    assert!(base > 0.0);

    // `cdMult` scales the whole hit.
    let buffed = blow(BlowCritDamage {
        mult: 1.5,
        p_atk_add: 0.0,
    });
    assert!(
        (buffed - base * 1.5).abs() < 1e-9,
        "cdMult multiplies the finished damage"
    );

    // `cdPatk` enters **inside** the bracket at ×6, so it is divided by
    // defence with the rest rather than added afterwards.
    let with_add = blow(BlowCritDamage {
        mult: 1.0,
        p_atk_add: 10.0,
    });
    assert!(
        (with_add - (base + (77.0 * 6.0 * 10.0 / 60.0))).abs() < 1e-9,
        "cdPatk lands inside the ×77/pDef bracket"
    );
}

/// …and the stats reach it from the world: `blow_crit_damage` reads the same
/// `CriticalDamage` family `crit_damage_auto` does, with the halving Java's
/// blow formula applies to the position and vulnerability halves, and scales
/// the sum of the two adds by half the physical-skill crit multiplier.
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

    // The plain multiplier is not halved. With no skill-crit stat the blow's
    // `calcCritDamage` is 2, so half of it leaves the add as it is.
    set_mul_modifier(&mut world, 3001, Stat::CriticalDamage, 1.4);
    set_add_modifier(&mut world, 3001, Stat::CriticalDamageAdd, 25.0);
    assert_close(blow(&world), (1.4, 25.0), "the attacker's own pair");

    // Position ×1.4 counts as 1.2 and vulnerability ×1.5 as 1.25; a skill
    // crit of ×1.5 makes `calcCritDamage` 2.5, and the target's 5 adds on.
    let mods = world
        .objects
        .get_component_mut::<StatModifiers>(&3001)
        .expect("mods");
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
