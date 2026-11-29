//! Essence's spirit damage: `Formulas.calcSpiritElementalCrit` and the
//! PvP and PvE halves of `calcSpiritElementalDamage`. The caller resolves the
//! attacker's spirit, the target's defence and the rolls; these are the
//! arithmetic.

use crate::data::elemental_spirit_data::superior;

/// `calcSpiritElementalCrit`: `min(rate * 10, 380) > Rnd.get(1000)`.
pub fn spirit_crit(crit_rate: f64, roll: i32) -> bool {
    (crit_rate * 10.0).min(380.0) > roll as f64
}

/// `calcSpiritElementalPvPDamage`: `(attack * 1.3 + base * 0.03 * attack) /
/// ln(max(attack, 5))`, clamped to 0..2295, and on a crit times `1 + (roll
/// + critDamage) / 100`, `crit_roll` being `Rnd.get(13, 20)`.
pub fn spirit_pvp_damage(attack: f64, crit_damage: f64, crit_roll: Option<i32>, base: f64) -> f64 {
    let mut damage =
        (((attack * 1.3) + (base * 0.03 * attack)) / attack.max(5.0).ln()).clamp(0.0, 2295.0);
    if let Some(roll) = crit_roll {
        damage *= 1.0 + ((roll as f64 + crit_damage) / 100.0);
    }
    damage
}

/// `calcSpiritElementalPvEDamage`: `|attack * 0.8|`, ×1.3 with a 1.3 bonus
/// against the element the attacker's beats, a 1.1 bonus against its own,
/// ×1.1 with a 1.1 bonus otherwise; a crit adds `|(40 + (9.2 + attack *
/// 0.048) * critDamage) * bonus + roll|`, `crit_roll` being `Rnd.get(-10,
/// 30)`. The result is `(damage + base) * bonus / ln(20 + base + damage)`.
pub fn spirit_pve_damage(
    attacker_type: i32,
    target_type: i32,
    attack: f64,
    crit_damage: f64,
    crit_roll: Option<i32>,
    base: f64,
) -> f64 {
    let mut damage = (attack * 0.8).abs();
    let bonus = if attacker_type == superior(target_type) {
        damage *= 1.3;
        1.3
    } else if target_type == attacker_type {
        1.1
    } else {
        damage *= 1.1;
        1.1
    };
    if let Some(roll) = crit_roll {
        damage += (((40.0 + ((9.2 + (attack * 0.048)) * crit_damage)) * bonus) + roll as f64).abs();
    }
    ((damage + base) * bonus) / (20.0 + base + damage).ln()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::elemental_spirit_data::{FIRE, WATER, WIND};

    #[test]
    fn the_crit_chance_caps_at_38_percent() {
        assert!(spirit_crit(10.0, 99));
        assert!(!spirit_crit(10.0, 100));
        assert!(spirit_crit(100.0, 379));
        assert!(!spirit_crit(100.0, 380));
    }

    #[test]
    fn pvp_damage() {
        // (1000 * 1.3 + 10000 * 0.03 * 1000) / ln(1000) ≈ 43619 → capped.
        assert_eq!(spirit_pvp_damage(1000.0, 0.0, None, 10000.0), 2295.0);
        let plain = spirit_pvp_damage(20.0, 0.0, None, 100.0);
        assert!((plain - (26.0 + 60.0) / 20f64.ln()).abs() < 1e-9);
        let crit = spirit_pvp_damage(20.0, 7.0, Some(13), 100.0);
        assert!((crit - plain * 1.2).abs() < 1e-9);
        assert_eq!(spirit_pvp_damage(-10.0, 0.0, None, 100.0), 0.0);
    }

    #[test]
    fn pve_damage_by_element() {
        let at = |attacker, target| spirit_pve_damage(attacker, target, 50.0, 0.0, None, 100.0);
        // Water beats fire: 40 × 1.3 = 52, (152 × 1.3) / ln(172).
        assert!((at(WATER, FIRE) - (152.0 * 1.3) / 172f64.ln()).abs() < 1e-9);
        // Its own element: 40, (140 × 1.1) / ln(160).
        assert!((at(FIRE, FIRE) - (140.0 * 1.1) / 160f64.ln()).abs() < 1e-9);
        // Anything else: 44, (144 × 1.1) / ln(164).
        assert!((at(WIND, FIRE) - (144.0 * 1.1) / 164f64.ln()).abs() < 1e-9);
        assert!((at(FIRE, 0) - (144.0 * 1.1) / 164f64.ln()).abs() < 1e-9);
        // A crit adds |(40 + (9.2 + 2.4) × 10) × 1.1 - 10| = 161.6.
        let crit = spirit_pve_damage(WIND, FIRE, 50.0, 10.0, Some(-10), 100.0);
        assert!((crit - (305.6 * 1.1) / 325.6f64.ln()).abs() < 1e-9);
    }
}
