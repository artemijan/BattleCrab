//! Parity round 11: the typed stat effects of `build/stats.rs`, checked
//! against L2J_Mobius 368d1d560b0
//! (`docs/salvation/parity-audit-2026-12-23-round11-stat-effects.md`).

use super::*;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::stats::{Stat, StatModifierType};

fn modifiers(id: i32, level: i32) -> Vec<StatModifierEffect> {
    dist::skills()
        .get(id, level)
        .unwrap_or_else(|| panic!("skill {id} level {level} loads"))
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some(*m),
            _ => None,
        })
        .collect()
}

/// `MpVampiricAttack` reads `params.getDouble("chance", 100)` at this
/// revision. Weapon Mastery (250) declares no `chance`, so its sum is
/// `amount × 100` and `MpVampiricChanceFinalizer`'s
/// `min(1, sum / (percent·100) / 100)` comes out at 1: every qualifying hit
/// drains. The port defaulted to 30 (a later revision's "Classic" value).
#[test]
fn weapon_mastery_mp_drain_defaults_to_a_certain_chance() {
    let mods = modifiers(250, 1);
    let percent = mods
        .iter()
        .find(|m| m.stat == Stat::AbsorbManaDamagePercent)
        .map(|m| m.amount)
        .expect("the absorb percentage");
    let sum = mods
        .iter()
        .find(|m| m.stat == Stat::MpVampiricSum)
        .map(|m| m.amount)
        .expect("the chance sum");
    assert!(percent > 0.0);
    let chance = (sum / (percent * 100.0) / 100.0).min(1.0);
    assert_eq!(chance, 1.0, "sum {sum} over percent {percent}");
}

/// `TwoHandedSwordBonus` pumps all of its eleven pairs. The two-handed sword
/// special abilities use three the port did not read: Haste (3840,
/// `pAtkSpeed` PER 5), Critical Damage (3844, `pCritDamage` DIFF 340 onto
/// `CRITICAL_DAMAGE_ADD`) and Critical Chance (3845, `pCritRate` DIFF 54.4).
/// All three loaded with no effect at all.
#[test]
fn two_handed_sword_specials_pump_their_pairs() {
    let sword = crate::data::item_data::kinds::WeaponType::Sword.mask_bit();
    for (id, stat, mode, amount) in [
        (3840, Stat::PhysicalAttackSpeed, StatModifierType::Per, 5.0),
        (3844, Stat::CriticalDamageAdd, StatModifierType::Diff, 340.0),
        (3845, Stat::CriticalRate, StatModifierType::Diff, 54.4),
    ] {
        let mods = modifiers(id, 1);
        assert!(
            mods.iter().any(|m| m.stat == stat
                && m.mode == mode
                && m.amount == amount
                && m.weapon_condition == sword
                && m.two_handed),
            "skill {id}: {mods:?}"
        );
    }
}

/// A passive pumps its `VampiricAttack` like a buff does. The passive path
/// kept only plain `StatModifier` effects, so the 69 passives carrying
/// `VampiricAttack` (and the `DamageShield`, `ReflectSkill`,
/// `ReduceDropPenalty` ones) gave nothing. Two-handed Sword of Vampiric Rage
/// (3842): `amount` 3, `chance` 30, no weapon condition on the effect itself.
#[test]
fn a_passive_vampiric_attack_reaches_the_stats() {
    const OID: i32 = 7811;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, OID, 0);
    let absorb = |w: &World| crate::game_loop::helpers::stat_add(w, OID, Stat::AbsorbDamagePercent);
    let before = absorb(&world);

    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(3842, 1);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        (absorb(&world) - before - 0.03).abs() < 1e-9,
        "3 % absorb from the passive: {} -> {}",
        before,
        absorb(&world)
    );
    assert!(
        (crate::game_loop::helpers::stat_add(&world, OID, Stat::VampiricSum) - 90.0).abs() < 1e-9,
        "and its 3 x 30 chance sum"
    );
}
