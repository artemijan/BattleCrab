/// A base of 0 or 100 is returned as is. A WIT gain of more than 20 gets a
/// further flat 20; the result is capped at 90.
#[must_use]
#[expect(
    clippy::float_cmp,
    reason = "`power` as the skill XML gives it, compared as in Java"
)]
pub fn calc_resurrect_restore_percent(base: f64, wit_bonus: f64) -> f64 {
    if base == 0.0 || base == 100.0 {
        return base;
    }
    let mut restore = base * wit_bonus;
    if (restore - base) > 20.0 {
        restore += 20.0;
    }
    restore.max(base).min(90.0)
}

/// The bounds of a debuff's landing chance, from `Player.ini`; the default is
/// 10/90.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandRateBounds {
    pub min: f64,
    pub max: f64,
}
impl Default for LandRateBounds {
    fn default() -> Self {
        Self {
            min: 10.0,
            max: 90.0,
        }
    }
}
impl LandRateBounds {
    #[must_use]
    pub fn of(cfg: &crate::config::CharacterConfig) -> Self {
        Self {
            min: cfg.min_abnormal_state_success_rate,
            max: cfg.max_abnormal_state_success_rate,
        }
    }
}

#[must_use]
pub fn calc_effect_land_rate(
    magic_level: i32,
    activate_rate: i32,
    lvl_bonus_rate: i32,
    target_level: i32,
    // Below 1 resists, above 1 is vulnerable; pass 1.0 for a non-debuff.
    debuff_resist_mod: f64,
    element_mod: f64,
    trait_mod: f64,
    // Subtracted inside the base, before the multipliers.
    target_basic_property: f64,
    // Multiplied after the clamp, so its 0 is a hard immunity that the floor
    // does not lift.
    basic_property_resist: f64,
    bounds: LandRateBounds,
) -> f64 {
    if activate_rate == -1 || activate_rate > 99 {
        return 100.0;
    }
    let magic_level = if magic_level <= -1 {
        target_level + 3
    } else {
        magic_level
    };
    let base_mod =
        f64::from((magic_level - target_level + 3) * lvl_bonus_rate + activate_rate + 30)
            - target_basic_property;
    // Invulnerability skips the clamp, so the floor cannot let the debuff land.
    if trait_mod <= 0.0 {
        return 0.0;
    }
    // Clamp after these multipliers, in this order; only
    // `basic_property_resist` is applied after the clamp.
    (base_mod * element_mod * trait_mod * debuff_resist_mod).clamp(bounds.min, bounds.max)
        * basic_property_resist
}

/// The jump from 1.0 to past 1.025 (or below 0.975) at a gap of ±1 is intended.
#[must_use]
pub fn calc_attribute_bonus(attack: f64, defence: f64) -> f64 {
    let diff = attack - defence;
    let curve = (diff.abs().powi(3) / 2.0).sqrt() * 0.0001;
    if diff > 0.0 {
        (1.025 + curve).min(1.25)
    } else if diff < 0.0 {
        (0.975 - curve).max(0.75)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_land_rate_clamps_and_special_cases() {
        for (why, magic_level, activate_rate, lvl_bonus_rate, target_level, expected) in [
            (
                "(35 - 5 + 3)·30 + 80 + 30 = 1100, capped",
                35,
                80,
                30,
                5,
                90.0,
            ),
            (
                "(35 - 80 + 3)·30 + 80 + 30 = -1150, floored",
                35,
                80,
                30,
                80,
                10.0,
            ),
            ("activateRate -1 is guaranteed", 35, -1, 30, 5, 100.0),
            ("above 99, a target 75 levels up", 5, 100, 30, 80, 100.0),
            ("no magic level: targetLevel + 3", -1, 10, 5, 20, 70.0),
        ] {
            let rate = calc_effect_land_rate(
                magic_level,
                activate_rate,
                lvl_bonus_rate,
                target_level,
                1.0,
                1.0,
                1.0,
                0.0,
                1.0,
                LandRateBounds::default(),
            );
            assert!((rate - expected).abs() < 1e-9, "{why}: {rate}");
        }
    }

    /// Stun Resistance 3 (30 %) takes 50 to 35; immunity gives 0, not the
    /// floor; a negative trait raises the rate.
    #[test]
    fn effect_land_rate_folds_the_trait_bonus_in_before_clamping() {
        let rate = |activate_rate, debuff_resist, element, trait_mod| {
            let bounds = LandRateBounds::default();
            calc_effect_land_rate(
                20,
                activate_rate,
                5,
                20,
                debuff_resist,
                element,
                trait_mod,
                0.0,
                1.0,
                bounds,
            )
        };
        for (why, debuff_resist, element, trait_mod, expected) in [
            ("(20 - 20 + 3)·5 + 5 + 30, unresisted", 1.0, 1.0, 1.0, 50.0),
            ("30 % trait resistance", 1.0, 1.0, 0.70, 35.0),
            (
                "a vulnerability (defence -15): 50 · 1.15",
                1.0,
                1.0,
                1.15,
                57.5,
            ),
            ("composes with the other two mods", 0.8, 1.25, 0.70, 35.0),
        ] {
            let got = rate(5, debuff_resist, element, trait_mod);
            assert!((got - expected).abs() < 1e-9, "{why}: {got}");
        }
        assert_eq!(rate(5, 1.0, 1.0, 0.0), 0.0);
        assert_eq!(rate(-1, 1.0, 1.0, 0.0), 100.0);
    }
}
