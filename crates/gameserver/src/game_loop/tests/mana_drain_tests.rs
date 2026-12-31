//! `MagicalAttackMp` — MP drain (G19).
//!
//! Mana Burn 1398 and Mana Storm 1399 carry **only** this effect, so before it
//! was ported both parsed to an empty effect list and were dropped whole: the
//! nukes cast, played their animation and drained nothing. Aura Sink 1102 and
//! Seal of Gloom 1210 pair it with an already-ported `ManaDamOverTime`, so they
//! landed but did none of the up-front damage.

use super::*;
use commons::number::ToNumber;
use data::model::formulas;
use data::model::formulas::magic::MagicFailure;
use data::model::skill::effects::SkillEffect;

// ---------------------------------------------------------------------------
// calcManaDam
// ---------------------------------------------------------------------------

/// `(sqrt(mAtk) * power * (targetMaxMp / 97)) / mDef`, term by term: it shares
/// no structure with the HP magic formula. The target's max MP multiplies
/// directly; spiritshots scale `mAtk` **before** the root (sqrt 2, not 2); a
/// crit triples, then clamps to the skill's own `criticalLimit`; and Java's
/// failure block only *halves* (no `damage = 1` floor on a full resist, as
/// `calcMagicDam` has).
#[test]
fn mana_dam_follows_the_java_formula() {
    use MagicFailure::{Half, None, Resisted};
    // sqrt(100)=10, ×power 20 = 200, ×(970/97 = 10) = 2000, ÷mDef 50 = 40.
    for (label, max_mp, shots, failure, crit, limit, want) in [
        ("plain", 970.0, 1.0, None, false, 7000.0, 40.0),
        ("double the pool", 1940.0, 1.0, None, false, 7000.0, 80.0),
        ("crit", 970.0, 1.0, None, true, 7000.0, 120.0),
        ("crit over the limit", 970.0, 1.0, None, true, 100.0, 100.0),
        ("shots", 970.0, 2.0, None, false, 7000.0, 40.0 * 2f64.sqrt()),
        ("half", 970.0, 1.0, Half, false, 7000.0, 20.0),
        ("resisted", 970.0, 1.0, Resisted, false, 7000.0, 20.0),
    ] {
        let d = formulas::magic::calc_mana_dam(
            100.0, 50.0, max_mp, 20.0, shots, failure, crit, limit, 1.0, 1.0,
        );
        assert!((d - want).abs() < 1e-9, "{label}: expected {want}, got {d}");
    }
}

// ---------------------------------------------------------------------------
// calcMagicAffected
// ---------------------------------------------------------------------------

/// The drain's own landing roll: twice the mAtk against the mDef, plus half a
/// gaussian, over 0 (strictly). The gaussian makes it a *roll* rather than a
/// threshold: a big enough swing flips either verdict.
#[test]
fn magic_affected_compares_attack_against_defence() {
    for (label, m_atk, defence, gaussian, lands) in [
        ("a dead heat", 100.0, 200.0, 0.0, false),
        ("more attack", 100.0, 50.0, 0.0, true),
        ("far more defence", 10.0, 500.0, 0.0, false),
        ("far more defence, a good draw", 10.0, 500.0, 4.0, true),
        ("no defence", 100.0, 0.0, 0.0, true),
        ("no defence, a bad draw", 100.0, 0.0, -4.0, false),
        // Java divides by zero and compares a NaN, which is false too.
        ("no attack, a good draw", 0.0, 0.0, 5.0, false),
    ] {
        let got = formulas::magic::calc_magic_affected(m_atk, defence, gaussian);
        assert_eq!(got, lands, "{label}");
    }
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
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Diff,
            1.0,
        ))],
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
        DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::ID.to_i16()
    ));
    assert!(!has_buff(&world, mob, 9930), "the drain woke the target");
}
