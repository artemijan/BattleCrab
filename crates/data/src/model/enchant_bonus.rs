use crate::item_data::kinds::{CrystalType, WeaponType};
use crate::item_data::{SLOT_HAIR, SLOT_HAIR2, SLOT_HAIRALL, SLOT_LR_HAND};

/// `blessed` counts only at R grade; below it the bonus does not depend on
/// grade.
#[must_use]
pub fn enchant_def_bonus(crystal: CrystalType, blessed: bool, enchant: i32) -> f64 {
    match crystal.plus() {
        CrystalType::R => {
            let b = blessed_bonus(blessed);
            2.0 * b * f64::from(enchant) + 6.0 * b * f64::from(0.max(enchant - 3))
        }
        _ => f64::from(enchant) + 3.0 * f64::from(0.max(enchant - 3)),
    }
}

fn blessed_bonus(blessed: bool) -> f64 {
    if blessed { 1.5 } else { 1.0 }
}

/// The last row covers D grade and no grade alike.
#[must_use]
pub fn enchant_m_atk_bonus(crystal: CrystalType, blessed: bool, enchant: i32) -> f64 {
    let over = f64::from(0.max(enchant - 3));
    let enchant = f64::from(enchant);
    match crystal.plus() {
        CrystalType::R => {
            let b = blessed_bonus(blessed);
            5.0 * b * enchant + 10.0 * b * over
        }
        CrystalType::S => 4.0 * enchant + 8.0 * over,
        CrystalType::A | CrystalType::B | CrystalType::C => 3.0 * enchant + 6.0 * over,
        _ => 2.0 * enchant + 4.0 * over,
    }
}

/// A polearm fills both hands but is paid as one-handed. D and no grade split
/// only ranged from the rest.
#[must_use]
pub fn enchant_p_atk_bonus(
    crystal: CrystalType,
    blessed: bool,
    body_part: i64,
    weapon_type: WeaponType,
    enchant: i32,
) -> f64 {
    let over = f64::from(0.max(enchant - 3));
    let e = f64::from(enchant);
    let two_hand = body_part == SLOT_LR_HAND && weapon_type != WeaponType::Pole;
    let ranged = matches!(
        weapon_type,
        WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow
    );
    let [two_hand_ranged, two_hand_melee, one_hand]: [f64; 3] = match crystal.plus() {
        CrystalType::R => [12.0, 7.0, 6.0].map(|rate| rate * blessed_bonus(blessed)),
        CrystalType::S => [10.0, 6.0, 5.0],
        CrystalType::A => [8.0, 5.0, 4.0],
        CrystalType::B | CrystalType::C => [6.0, 4.0, 3.0],
        _ if ranged => [4.0; 3],
        _ => [2.0; 3],
    };
    let per_level = match (two_hand, ranged) {
        (true, true) => two_hand_ranged,
        (true, false) => two_hand_melee,
        (false, _) => one_hand,
    };
    per_level * (e + 2.0 * over)
}

/// A hair accessory counts for both defences even if it declares neither;
/// anything else must already have the stat.
#[must_use]
pub fn enchant_bonus_applies(body_part: i64, declares_stat: bool, is_defence_stat: bool) -> bool {
    if body_part == SLOT_HAIR || body_part == SLOT_HAIR2 || body_part == SLOT_HAIRALL {
        is_defence_stat
    } else {
        declares_stat
    }
}

/// `(plain, blessed)` rates, each paid as `rate·max(e − 3, 0) + rate·max(e − 6,
/// 0)`.
#[derive(Debug, Clone, Copy)]
pub struct BodyPartRate {
    pub plain: f64,
    pub blessed: f64,
}

pub const BODY_PART_P_ATK: BodyPartRate = BodyPartRate {
    plain: 2.0,
    blessed: 3.0,
};
pub const BODY_PART_M_ATK: BodyPartRate = BodyPartRate {
    plain: 1.4,
    blessed: 2.0,
};
pub const BODY_PART_CRIT: BodyPartRate = BodyPartRate {
    plain: 0.34,
    blessed: 0.5,
};
pub const BODY_PART_ACCURACY_EVASION: BodyPartRate = BodyPartRate {
    plain: 0.2,
    blessed: 0.3,
};
pub const BODY_PART_SPEED: BodyPartRate = BodyPartRate {
    plain: 0.6,
    blessed: 1.0,
};

/// Only R-grade armour at +4 or more, and only on a player.
#[must_use]
pub fn body_part_enchant_bonus(
    crystal: CrystalType,
    blessed: bool,
    enchant: i32,
    rate: BodyPartRate,
) -> f64 {
    if enchant < 4 || crystal.plus() != CrystalType::R {
        return 0.0;
    }
    let r = if blessed { rate.blessed } else { rate.plain };
    (r * f64::from(0.max(enchant - 3))) + (r * f64::from(0.max(enchant - 6)))
}

/// Without the brooch jewel, which the caller adds. A servitor's shots stay at
/// 1.
#[must_use]
pub fn shots_bonus(weapon_enchant_level: i32) -> f64 {
    1.0 + f64::from(weapon_enchant_level.max(0)) * 0.7 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blessed_scales_only_the_r_arms() {
        assert_eq!(enchant_def_bonus(CrystalType::R, false, 6), 30.0);
        assert_eq!(enchant_def_bonus(CrystalType::R95, true, 6), 45.0);
        assert_eq!(enchant_def_bonus(CrystalType::S, true, 6), 15.0);
        assert_eq!(enchant_m_atk_bonus(CrystalType::R, true, 4), 45.0);
        assert_eq!(enchant_m_atk_bonus(CrystalType::S, true, 4), 24.0);
        let bow = |blessed| {
            enchant_p_atk_bonus(CrystalType::R, blessed, SLOT_LR_HAND, WeaponType::Bow, 5)
        };
        assert_eq!(bow(false), 108.0);
        assert_eq!(bow(true), 162.0);
    }

    #[test]
    fn body_part_bonus_starts_at_plus_four_on_r_grade() {
        assert_eq!(
            body_part_enchant_bonus(CrystalType::R, false, 3, BODY_PART_P_ATK),
            0.0
        );
        assert_eq!(
            body_part_enchant_bonus(CrystalType::R, false, 4, BODY_PART_P_ATK),
            2.0
        );
        assert_eq!(
            body_part_enchant_bonus(CrystalType::S84, false, 10, BODY_PART_P_ATK),
            0.0
        );
        assert_eq!(
            body_part_enchant_bonus(CrystalType::R, true, 7, BODY_PART_CRIT),
            2.5
        );
        assert!(
            (body_part_enchant_bonus(CrystalType::R99, false, 8, BODY_PART_SPEED) - 4.2).abs()
                < 1e-12
        );
    }

    #[test]
    fn shots_bonus_is_seven_tenths_of_a_percent_per_level() {
        assert_eq!(shots_bonus(0), 1.0);
        assert!((shots_bonus(10) - 1.07).abs() < 1e-12);
    }
}
