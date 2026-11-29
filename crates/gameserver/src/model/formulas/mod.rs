//! Port of `model/stats/Formulas.java`, scoped to what the single-target cast
//! pipeline needs: magic damage, magic crit, cast timing, heal, and the
//! cast-break-on-hit roll. Every function documents the Java method it ports
//! and which terms are dropped. The dropped terms are identity values for an
//! unarmed, shotless player: `SHOTS_BONUS`/spiritshots (1.0/absent),
//! `RANDOM_DAMAGE` (weapon-supplied, unarmed = 0 →
//! randomMod 1.0), pvp/pve config multipliers (1.0 by default),
//! `MAGICAL_SKILL_POWER` (1.0).
//!
//! The **attribute** mod is real since the G19 attributes slice
//! ([`land_rate::calc_attribute_bonus`]) and the **trait** mods since the G20 trait slice
//! (`skills::effects::skill_trait_mod`) — callers multiply both in at Java's
//! spots rather than this module folding them, which is why the signatures
//! stop short of them.

pub mod elemental_spirit;
pub mod heal;
pub mod land_rate;
pub mod magic;
pub mod physical;
pub mod progression;
pub mod timing;

/// Essence's AoE term, which `calcMagicDam` and the `PhysicalDamage` family
/// apply last, after the crit add:
///
/// ```java
/// if (skill.hasNegativeEffect() && (skill.getAffectLimit() > 0))
/// {
///     damage *= Math.max((attacker.getMul(AREA_OF_EFFECT_DAMAGE_MODIFY, 1) - target.getValue(AREA_OF_EFFECT_DAMAGE_DEFENCE, 0)), 0.01);
///     damage -= target.getValue(AREA_OF_EFFECT_DAMAGE_DEFENCE_ADD, 0);
/// }
/// ```
///
/// The gate is the caller's; this is the arithmetic. The defence is
/// subtracted from the attacker's multiplier rather than dividing it, and the
/// flat add can take the hit below zero — the callers' `max(1, …)` floors it.
pub fn aoe_damage(damage: f64, modify: f64, defence: f64, defence_add: f64) -> f64 {
    damage * (modify - defence).max(0.01) - defence_add
}

#[cfg(test)]
mod tests {
    use super::aoe_damage;

    /// The attacker's multiplier less the target's defence, floored at 0.01,
    /// then the flat add off the top.
    #[test]
    fn aoe_damage_subtracts_defence_from_the_modifier() {
        assert_eq!(aoe_damage(1000.0, 1.0, 0.0, 0.0), 1000.0);
        assert!((aoe_damage(1000.0, 1.2, 0.3, 0.0) - 900.0).abs() < 1e-9);
        assert!((aoe_damage(1000.0, 1.0, 0.3, 50.0) - 650.0).abs() < 1e-9);
        // The floor: 1000 · 0.01 − 0.
        assert!((aoe_damage(1000.0, 1.0, 5.0, 0.0) - 10.0).abs() < 1e-9);
        // The add can take it below zero; the callers floor at 1.
        assert!(aoe_damage(100.0, 1.0, 0.0, 500.0) < 0.0);
    }
}
