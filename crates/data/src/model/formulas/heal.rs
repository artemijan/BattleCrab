#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealCaster {
    PlayerMage,
    PlayerFighter,
    /// A summon takes the shot arm even with no shot charged.
    Summon,
    Npc,
}

/// Returns `power` plus the shot and M.Atk terms only; multipliers, crit and
/// overheal clamp are the caller's. An NPC gets blessed-shot strength from any
/// shot, and a summon gets the mage arm even with no shot.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_heal(
    m_atk: f64,
    sps: bool,
    bss: bool,
    mp_consume: i32,
    caster: HealCaster,
    shots_bonus: f64,
    grade_mul: f64,
) -> f64 {
    let shot = sps || bss;
    let (static_bonus, m_atk_mul) =
        if (shot && caster == HealCaster::PlayerMage) || caster == HealCaster::Summon {
            (
                f64::from(mp_consume) * if bss { 2.4 } else { 1.0 },
                if bss { 4.0 } else { 2.0 } * shots_bonus,
            )
        } else if shot && caster == HealCaster::Npc {
            (2.4 * f64::from(mp_consume), 4.0 * shots_bonus)
        } else {
            (
                0.0,
                if bss {
                    grade_mul * 4.0
                } else {
                    grade_mul + 1.0
                },
            )
        };
    static_bonus + (m_atk_mul * m_atk).sqrt()
}

pub fn weapon_grade_mul(crystal: Option<crate::item_data::kinds::CrystalType>) -> f64 {
    use crate::item_data::kinds::CrystalType;
    match crystal.map(CrystalType::plus) {
        Some(CrystalType::R) => 4.0,
        Some(CrystalType::S) => 2.0,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::kinds::CrystalType;

    #[test]
    fn heal_matches_java_formula() {
        use HealCaster::{Npc, PlayerFighter, PlayerMage, Summon};
        assert!(
            (83.0 + calc_heal(50.0, false, false, 0, PlayerMage, 1.0, 1.0) - 93.0).abs() < 1e-9
        );
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, PlayerMage, 1.0, 1.0) - 133.0).abs() < 1e-9
        );
        assert!(
            (83.0 + calc_heal(50.0, false, true, 40, PlayerMage, 1.0, 1.0)
                - (83.0 + 96.0 + 200.0_f64.sqrt()))
            .abs()
                < 1e-9
        );

        // A fighter falls to the grade arm: no static bonus, ×2 (grade 1 + 1)
        // with an ungraded weapon, no shots bonus.
        let grade_arm = 83.0 + (2.0 * 50.0f64).sqrt();
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, PlayerFighter, 1.03, 1.0) - grade_arm).abs()
                < 1e-9
        );
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, PlayerFighter, 1.03, 2.0)
                - (83.0 + 150.0f64.sqrt()))
            .abs()
                < 1e-9
        );
        assert!(
            (83.0 + calc_heal(50.0, false, true, 40, PlayerFighter, 1.03, 2.0)
                - (83.0 + 400.0f64.sqrt()))
            .abs()
                < 1e-9
        );
        assert_eq!(weapon_grade_mul(None), 1.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::A)), 1.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::S84)), 2.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::R99)), 4.0);
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, Npc, 1.03, 1.0)
                - (83.0 + 96.0 + (4.0 * 1.03 * 50.0f64).sqrt()))
            .abs()
                < 1e-9
        );
        assert!(
            (83.0 + calc_heal(50.0, false, false, 40, Summon, 1.03, 1.0)
                - (83.0 + 40.0 + (2.0 * 1.03 * 50.0f64).sqrt()))
            .abs()
                < 1e-9
        );
    }
}
