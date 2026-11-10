//! `TwoHandedBluntBonus` / `TwoHandedSwordBonus` (G19).
//!
//! Frenzy 176, Two-handed Weapon Mastery 293, Sword Expert 1609, Titanic
//! Weapon 45414 and a few more grant extra stats — but **only** while a
//! matching *two-handed* weapon is equipped.
//! Both conditions are separate axes: a one-handed mace fails the slot test
//! even though it passes the weapon-type one.

use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

/// The `(stat, weapon_mask_set, two_handed)` triples a skill contributes.
fn conditioned(
    skills: &crate::data::skill_data::SkillData,
    id: i32,
    level: i32,
) -> Vec<(Stat, bool, bool)> {
    skills
        .get(id, level)
        .unwrap_or_else(|| panic!("skill {id} level {level} loads"))
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) if m.two_handed => {
                Some((m.stat, m.weapon_condition != 0, m.two_handed))
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Every two-handed modifier a skill level contributes, as
/// `(stat, mode, amount, weapon mask)`.
fn two_handed(
    skills: &crate::data::skill_data::SkillData,
    id: i32,
    level: i32,
) -> Vec<(Stat, StatModifierType, f64, u32)> {
    skills
        .get(id, level)
        .unwrap_or_else(|| panic!("skill {id} level {level} loads"))
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) if m.two_handed => {
                Some((m.stat, m.mode, m.amount, m.weapon_condition))
            }
            _ => None,
        })
        .collect()
}

fn sword() -> u32 {
    crate::data::item_data::kinds::WeaponType::Sword.mask_bit()
}

fn blunt() -> u32 {
    crate::data::item_data::kinds::WeaponType::Blunt.mask_bit()
}

/// Two-handed Weapon Mastery 293 level 1: a sword and a blunt bonus of
/// +4.5 P. Atk. each. Its `<accuracyAmount>` is not a key the handler reads
/// (Java's is `pAccuracyAmount`), so no accuracy lands — kept from Java.
#[test]
fn the_mastery_covers_both_weapon_families() {
    let skills = super::dist::skills_owned();
    assert_eq!(
        two_handed(&skills, 293, 1),
        vec![
            (Stat::PhysicalAttack, StatModifierType::Diff, 4.5, sword()),
            (Stat::PhysicalAttack, StatModifierType::Diff, 4.5, blunt()),
        ]
    );
    // `conditioned` sees every one weapon-gated too.
    assert!(
        conditioned(&skills, 293, 1)
            .iter()
            .all(|&(_, gated, _)| gated)
    );
}

/// Frenzy 176: `pAtkMode PER` → +10 %, sword only.
#[test]
fn frenzy_is_a_sword_percentage() {
    let skills = super::dist::skills_owned();
    assert_eq!(
        two_handed(&skills, 176, 1),
        vec![(Stat::PhysicalAttack, StatModifierType::Per, 10.0, sword())]
    );
}

/// The Essence handler's other pairs: Sword Expert 1609 adds attack speed,
/// and Titanic Weapon 45414 the two ranges (`SkillBonusRange` is Java's
/// `MAGIC_ATTACK_RANGE`) — the port read only pAtk and accuracy before.
#[test]
fn the_speed_and_range_pairs_land() {
    let skills = super::dist::skills_owned();
    assert_eq!(
        two_handed(&skills, 1609, 1),
        vec![
            (Stat::PhysicalAttack, StatModifierType::Diff, 40.0, sword()),
            (
                Stat::PhysicalAttackSpeed,
                StatModifierType::Diff,
                30.0,
                sword()
            ),
        ]
    );
    assert_eq!(
        two_handed(&skills, 45414, 1),
        vec![
            (
                Stat::PhysicalAttackSpeed,
                StatModifierType::Diff,
                100.0,
                sword()
            ),
            (
                Stat::PhysicalAttackRange,
                StatModifierType::Diff,
                100.0,
                sword()
            ),
            (
                Stat::MagicAttackRange,
                StatModifierType::Diff,
                100.0,
                sword()
            ),
        ]
    );
}

/// The two conditions are independent axes — the weapon-type mask is set *and*
/// the two-handed flag is set, rather than one standing in for the other.
#[test]
fn the_weapon_and_slot_conditions_are_separate_axes() {
    let skills = super::dist::skills_owned();
    let effects: Vec<_> = skills
        .get(293, 1)
        .unwrap()
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some((m.weapon_condition, m.two_handed)),
            _ => None,
        })
        .collect();
    assert!(
        effects.iter().all(|(mask, two)| *mask != 0 && *two),
        "both conditions are recorded, not conflated: {effects:?}"
    );
}

// ---------------------------------------------------------------------------
// The slot condition
// ---------------------------------------------------------------------------

/// `two_handed_weapon_equipped` reads the weapon template's `bodypart`, so a
/// one-handed weapon fails even with an empty off-hand — inferring "two-handed"
/// from an empty left hand would wrongly match an unarmed or shield-less
/// one-hander.
#[test]
fn the_slot_condition_reads_the_weapon_bodypart() {
    let items = super::dist::items();

    // A two-handed weapon really is marked `lrhand` in the datapack, and a
    // one-handed one is not — the premise the condition rests on.
    let first_in_slot =
        |slot: i64| (1..=1000).find(|&id| items.get(id).is_some_and(|t| t.body_part == slot));
    let two_handed = first_in_slot(crate::data::item_data::SLOT_LR_HAND);
    let one_handed = first_in_slot(crate::data::item_data::SLOT_R_HAND);
    assert!(two_handed.is_some(), "the dist has two-handed weapons");
    assert!(
        one_handed.is_some(),
        "and one-handed ones, which must not qualify"
    );
    assert_ne!(two_handed, one_handed);
}

/// A bonus that is *not* two-handed-gated is unaffected by the new axis — the
/// vast majority of the datapack, and the case that must not regress.
#[test]
fn an_unconditioned_modifier_is_not_two_handed_gated() {
    let skills = super::dist::skills_owned();
    // Death Whisper 1242: a plain crit-damage buff, no conditions at all.
    let dw = skills.get(1242, 1).expect("Death Whisper loads");
    assert!(
        dw.effects
            .iter()
            .all(|e| !matches!(e, SkillEffect::StatModifier(m) if m.two_handed)),
        "no stray two-handed gating"
    );
}

/// `Default for StatModifierEffect` — added so condition axes can be appended
/// without breaking every literal. An unconditioned modifier is the default.
#[test]
fn stat_modifier_default_is_unconditioned() {
    let d = crate::model::skill::effects::StatModifierEffect::default();
    assert_eq!(d.armor_condition, 0);
    assert_eq!(d.weapon_condition, 0);
    assert!(!d.two_handed);
    assert!(d.qualifier.is_none());
}
