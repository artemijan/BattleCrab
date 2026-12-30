//! `MagicalAttackMp` — MP drain (G19).
//!
//! Mana Burn 1398 and Mana Storm 1399 carry **only** this effect, so before it
//! was ported both parsed to an empty effect list and were dropped whole: the
//! nukes cast, played their animation and drained nothing. Aura Sink 1102 and
//! Seal of Gloom 1210 pair it with an already-ported `ManaDamOverTime`, so they
//! landed but did none of the up-front damage.

use super::*;
use data::model::formulas;
use data::model::formulas::magic::MagicFailure;
use data::model::skill::effects::SkillEffect;

// ---------------------------------------------------------------------------
// calcManaDam
// ---------------------------------------------------------------------------

/// `(sqrt(mAtk) * power * (targetMaxMp / 97)) / mDef` — worth pinning term by
/// term, because it shares no structure with the HP magic formula.
#[test]
fn mana_dam_follows_the_java_formula() {
    // sqrt(100)=10, ×power 20 = 200, ×(970/97 = 10) = 2000, ÷mDef 50 = 40.
    let d = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    assert!((d - 40.0).abs() < 1e-9, "expected 40, got {d}");
}

/// The target's **max MP is a direct multiplier** — the same nuke drains far
/// more from a high-MP mage than from a fighter. This is the term that makes
/// the effect feel different from an HP nuke.
#[test]
fn a_bigger_mp_pool_is_drained_harder() {
    let small = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        500.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    let big = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        1000.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    assert!(
        (big - small * 2.0).abs() < 1e-9,
        "double the pool, double the drain: {small} -> {big}"
    );
}

/// A crit triples the drain and then clamps to the skill's own
/// `criticalLimit` — a cap with no equivalent in any HP formula.
#[test]
fn a_crit_triples_the_drain_and_then_clamps_to_the_limit() {
    let base = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    let crit = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        true,
        7000.0,
        1.0,
        1.0,
    );
    assert!((crit - base * 3.0).abs() < 1e-9, "×3 when under the cap");

    // Same crit against a 100 cap: clamped, not tripled.
    let capped = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        true,
        100.0,
        1.0,
        1.0,
    );
    assert!(
        (capped - 100.0).abs() < 1e-9,
        "clamped to criticalLimit, got {capped}"
    );
}

/// Spiritshots scale `mAtk` **before** the square root, so the drain grows by
/// `sqrt(bonus)` rather than the bonus itself — the opposite of how
/// `calc_magic_dam` applies them.
#[test]
fn spiritshots_scale_matk_before_the_square_root() {
    let plain = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    let sps = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        2.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    assert!(
        (sps - plain * 2.0_f64.sqrt()).abs() < 1e-9,
        "×sqrt(2), not ×2: {plain} -> {sps}"
    );
}

/// Java's failure block here only ever *halves* — unlike `calcMagicDam` there
/// is no `damage = 1` floor on a full resist, so both verdicts do the same
/// thing. Ported as written.
#[test]
fn a_resisted_drain_is_halved_not_floored() {
    let full = formulas::magic::calc_mana_dam(
        100.0,
        50.0,
        970.0,
        20.0,
        1.0,
        MagicFailure::None,
        false,
        7000.0,
        1.0,
        1.0,
    );
    for failure in [MagicFailure::Half, MagicFailure::Resisted] {
        let d = formulas::magic::calc_mana_dam(
            100.0, 50.0, 970.0, 20.0, 1.0, failure, false, 7000.0, 1.0, 1.0,
        );
        assert!((d - full / 2.0).abs() < 1e-9, "{failure:?} halves, got {d}");
    }
}

// ---------------------------------------------------------------------------
// calcMagicAffected
// ---------------------------------------------------------------------------

/// The drain's own landing roll: a noisy mAtk-vs-mDef comparison. With the
/// gaussian pinned to 0 the deterministic term decides, so equal attack and
/// defence sits exactly on the boundary (`d > 0` is strict → refused).
#[test]
fn magic_affected_compares_attack_against_defence() {
    // attack = 2*mAtk = 200 vs defence 200 → d = 0, refused (strict >).
    assert!(
        !formulas::magic::calc_magic_affected(100.0, 200.0, 0.0),
        "a dead heat does not land"
    );
    // A clear mAtk edge lands.
    assert!(
        formulas::magic::calc_magic_affected(100.0, 50.0, 0.0),
        "more attack than defence lands"
    );
    // And a clear deficit does not.
    assert!(
        !formulas::magic::calc_magic_affected(10.0, 500.0, 0.0),
        "far more defence than attack fails"
    );
}

/// The gaussian is what makes it a *roll* rather than a threshold: a big enough
/// swing flips either verdict.
#[test]
fn the_gaussian_can_flip_the_verdict_either_way() {
    // Overwhelming attack, but a bad enough draw still fails.
    assert!(
        formulas::magic::calc_magic_affected(100.0, 0.0, 0.0),
        "baseline lands"
    );
    assert!(
        !formulas::magic::calc_magic_affected(100.0, 0.0, -4.0),
        "a bad draw loses it"
    );
    // Overwhelming defence, but a good enough draw lands it.
    assert!(
        !formulas::magic::calc_magic_affected(10.0, 500.0, 0.0),
        "baseline fails"
    );
    assert!(
        formulas::magic::calc_magic_affected(10.0, 500.0, 4.0),
        "a good draw wins it"
    );
}

/// A zero-mAtk actor would divide by zero in Java and get NaN (which compares
/// false); the port guards explicitly and reaches the same verdict.
#[test]
fn a_zero_attack_actor_never_lands_the_drain() {
    assert!(
        !formulas::magic::calc_magic_affected(0.0, 0.0, 5.0),
        "no attack, no drain, whatever the roll"
    );
}

// ---------------------------------------------------------------------------
// The cast, end to end
// ---------------------------------------------------------------------------

/// Round 7, `calcManaDam`'s failure and the handler's tail:
///
/// - the failure is **one** `calcMagicSuccess` roll, not `calcMagicDam`'s pair,
///   and its line is "damage is decreased because C1 resisted C2's magic"
///   (2280);
/// - a drain that took MP ends the target's `removedOnDamage` effects
///   (`stopEffectsOnDamage`), as a hit would.
#[test]
fn a_resisted_mana_drain_rolls_once_and_wakes_its_target() {
    use crate::game_loop::skills::abnormal::has_buff;
    use commons::system_messages::generated::DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC;
    use data::model::skill::Skill;
    use data::model::skill::effects::StatModifierEffect;
    use data::model::skill::target::OperateType;
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mob = NPC_OID + 16;
    add_test_npc(&mut world, mob, 40001, "Monster", 5, 40, 0, 0);

    // A sleep stand-in: any buff that `removedOnDamage` ends.
    let nap = Skill {
        id: 9930,
        level: 1,
        name: "Nap".into(),
        operate_type: OperateType::Active,
        is_continuous: true,
        magic_level: 1,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: "NAP".into(),
        removed_on_damage: true,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 1.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(nap.clone());
    effects::apply_continuous_effects(&mut world, 3001, mob, &nap, None);
    assert!(has_buff(&world, mob, 9930), "the nap landed");

    let drain_skill = Skill {
        id: 9931,
        level: 1,
        name: "Drain".into(),
        operate_type: OperateType::Active,
        magic_type: 1,
        magic_level: 1,
        activate_rate: -1,
        effect_point: -100,
        effects: vec![SkillEffect::MagicalDamageMp {
            power: 1000.0,
            critical: false,
            critical_limit: 0.0,
        }],
        ..Default::default()
    };
    drain(&mut a_rx);
    // The `calcMagicAffected` gaussian (u1 = 1e-6, u2 = 0: +5.3 sd,
    // affected), then the failure roll: 99 is over the 97 % success rate. No
    // shield, so no shield roll; `critical` is off, so no magic crit. The
    // trailing 0 is the second roll `calcMagicDam`'s failure would take and
    // `calcManaDam`'s does not.
    world.force_rolls([1, 0, 99, 0]);
    effects::apply_skill_effects(&mut world, 3001, mob, &drain_skill);

    assert_eq!(world.forced_rolls_len(), 1, "one failure roll, not two");
    assert!(has_sm(
        &drain(&mut a_rx),
        DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::ID as i16
    ));
    assert!(!has_buff(&world, mob, 9930), "the drain woke the target");
}
