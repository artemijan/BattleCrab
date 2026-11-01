//! `IStatFunction.calcEnchantedItemBonus` and its three tables — the extra
//! P.Atk / M.Atk / P.Def / M.Def an **enchanted** piece of gear contributes —
//! `calcEnchantBodyPart`'s R-grade armour bonuses, and `ShotsBonusFinalizer`'s
//! enchant-scaled soulshot/spiritshot multiplier.
//!
//! These are not `Formulas` entries; they live on Java's `IStatFunction`
//! interface and are folded into `PAttackFinalizer`, `MAttackFinalizer`,
//! `PDefenseFinalizer` and `MDefenseFinalizer` before those apply their stat
//! bonus and level mod. `Stat.SHOTS_BONUS` has a finalizer of its own and is
//! read by every shot-carrying damage formula.
//!
//! **The shape that matters in all four tables** is `k·enchant + m·max(0,
//! enchant − 3)`: the first three enchant levels pay `k` each, every level past
//! +3 pays more. It is why +4 is the wall retail players talk about.
//!
//! Essence rewrote the tables: S and A are graded apart, B/C/D share a row, M.Def
//! has its own table, the R and blessed arms are gone, Immortality weapons pay
//! a flat amount per level, and Frost Lord weapons earn extra past +7.

use crate::data::item_data::kinds::{CrystalType, WeaponType};
use crate::data::item_data::{SLOT_HAIR, SLOT_HAIR2, SLOT_HAIRALL, SLOT_LR_HAND};

/// The piece an enchant table reads.
#[derive(Debug, Clone, Copy)]
pub struct EnchantedPiece {
    pub item_id: i32,
    pub crystal: CrystalType,
    pub body_part: i64,
    /// `WeaponType::None` for armor and jewels.
    pub weapon_type: WeaponType,
    pub immortality_weapon: bool,
    pub enchant: i32,
}

impl EnchantedPiece {
    fn over(&self) -> f64 {
        0.max(self.enchant - 3) as f64
    }

    /// `getFrostLordWeaponBonus`: 1 for a Frost Lord weapon (95725–95737,
    /// 96751–96763) at +8 and up.
    fn frost(&self) -> f64 {
        let frost_lord =
            (95725..=95737).contains(&self.item_id) || (96751..=96763).contains(&self.item_id);
        if self.enchant >= 8 && frost_lord {
            1.0
        } else {
            0.0
        }
    }

    /// The Frost Lord term: `frost × k × max(0, enchant − 7)`.
    fn frost_term(&self, k: f64) -> f64 {
        self.frost() * k * 0.max(self.enchant - 7) as f64
    }

    /// `bodyPart == LR_HAND && itemType != POLE` — "two-handed, but a polearm
    /// is paid as one-handed".
    fn two_handed(&self) -> bool {
        self.body_part == SLOT_LR_HAND && self.weapon_type != WeaponType::Pole
    }
}

/// Java `WeaponType.isRanged()`: bows, crossbows and Essence's pistols.
fn is_ranged(t: WeaponType) -> bool {
    matches!(
        t,
        WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow | WeaponType::Pistols
    )
}

/// `IStatFunction.calcEnchantDefBonus` (P.Def): S `7e + 14x`, A `4e + 5x`,
/// every other grade `e + 3x`, with `x = max(0, e − 3)`.
pub fn enchant_p_def_bonus(crystal: CrystalType, enchant: i32) -> f64 {
    let over = 0.max(enchant - 3) as f64;
    let e = enchant as f64;
    match crystal.plus() {
        CrystalType::S => 7.0 * e + 14.0 * over,
        CrystalType::A => 4.0 * e + 5.0 * over,
        _ => e + 3.0 * over,
    }
}

/// `IStatFunction.calcEnchantmDefBonus` (M.Def): S `5e + 10x`, A `3e + 4x`,
/// every other grade `e + 3x`.
pub fn enchant_m_def_bonus(crystal: CrystalType, enchant: i32) -> f64 {
    let over = 0.max(enchant - 3) as f64;
    let e = enchant as f64;
    match crystal.plus() {
        CrystalType::S => 5.0 * e + 10.0 * over,
        CrystalType::A => 3.0 * e + 4.0 * over,
        _ => e + 3.0 * over,
    }
}

/// `IStatFunction.calcEnchantMatkBonus`: S `10e + 20x`; A `6e + 12x` plus the
/// Frost Lord `18·max(0, e − 7)`, or a flat 55 (blunt) / 50 per level for an
/// Immortality weapon; B/C/D `3e + 3x`; no grade `2e + 2x`.
pub fn enchant_m_atk_bonus(piece: &EnchantedPiece) -> f64 {
    let e = piece.enchant as f64;
    let over = piece.over();
    match piece.crystal.plus() {
        CrystalType::S => 10.0 * e + 20.0 * over,
        CrystalType::A if piece.immortality_weapon => {
            if piece.weapon_type == WeaponType::Blunt {
                55.0 * e
            } else {
                50.0 * e
            }
        }
        CrystalType::A => 6.0 * e + 12.0 * over + piece.frost_term(18.0),
        CrystalType::B | CrystalType::C | CrystalType::D => 3.0 * e + 3.0 * over,
        _ => 2.0 * e + 2.0 * over,
    }
}

/// `IStatFunction.calcEnchantedPAtkBonus`, split by grade, two-handedness and
/// range:
///
/// | grade | two-handed ranged | two-handed | one-handed |
/// |---|---|---|---|
/// | S | `31e + 62x` | `19e + 38x` | `15e + 30x` |
/// | A | `16e + 32x` (+48 frost) | `12e + 24x` (+36 frost) | `10e + 20x` (+30 frost) |
/// | A Immortality | `128e` | `96e` | `80e` |
/// | B/C/D | `8e + 8x` | `5e + 5x` | `4e + 4x` |
///
/// With no grade it is `4e + 4x` for a ranged weapon, else `2e + 2x`.
pub fn enchant_p_atk_bonus(piece: &EnchantedPiece) -> f64 {
    let e = piece.enchant as f64;
    let over = piece.over();
    let ranged = is_ranged(piece.weapon_type);
    let two_handed = piece.two_handed();
    match piece.crystal.plus() {
        CrystalType::S => {
            if two_handed {
                if ranged {
                    31.0 * e + 62.0 * over
                } else {
                    19.0 * e + 38.0 * over
                }
            } else {
                15.0 * e + 30.0 * over
            }
        }
        CrystalType::A => {
            if two_handed {
                if ranged {
                    if piece.immortality_weapon {
                        128.0 * e
                    } else {
                        16.0 * e + 32.0 * over + piece.frost_term(48.0)
                    }
                } else if piece.immortality_weapon {
                    96.0 * e
                } else {
                    12.0 * e + 24.0 * over + piece.frost_term(36.0)
                }
            } else if piece.immortality_weapon {
                80.0 * e
            } else {
                10.0 * e + 20.0 * over + piece.frost_term(30.0)
            }
        }
        CrystalType::B | CrystalType::C | CrystalType::D => {
            if two_handed {
                if ranged {
                    8.0 * e + 8.0 * over
                } else {
                    5.0 * e + 5.0 * over
                }
            } else {
                4.0 * e + 4.0 * over
            }
        }
        _ => {
            if ranged {
                4.0 * e + 4.0 * over
            } else {
                2.0 * e + 2.0 * over
            }
        }
    }
}

/// `IStatFunction.calcEnchantedItemBonus`'s per-item gate:
///
/// ```java
/// final int bodypart = item.getBodyPart();
/// if ((bodypart == SLOT_HAIR) || (bodypart == SLOT_HAIR2) || (bodypart == SLOT_HAIRALL))
/// {
///     if ((stat != Stat.PHYSICAL_DEFENCE) && (stat != Stat.MAGICAL_DEFENCE)) continue;
/// }
/// else if (item.getStats(stat, 0) <= 0)
/// {
///     continue;
/// }
/// ```
///
/// A **hair accessory counts for both defences whether or not it declares
/// one** — Java's own comment there says the client shows pDef while the scroll
/// promises mDef, and it resolves the disagreement by paying both. Everything
/// else has to already carry a positive value for the stat being finalized,
/// which is what keeps an enchanted necklace out of the P.Atk sum.
pub fn enchant_bonus_applies(body_part: i64, declares_stat: bool, is_defence_stat: bool) -> bool {
    if body_part == SLOT_HAIR || body_part == SLOT_HAIR2 || body_part == SLOT_HAIRALL {
        is_defence_stat
    } else {
        declares_stat
    }
}

/// The per-level rate of one `calcEnchantBodyPartBonus` override — `(plain,
/// blessed)`, each paid as `rate·max(e − 3, 0) + rate·max(e − 6, 0)`.
#[derive(Debug, Clone, Copy)]
pub struct BodyPartRate {
    pub plain: f64,
    pub blessed: f64,
}

/// `PAttackFinalizer` (chest): 2 / 3.
pub const BODY_PART_P_ATK: BodyPartRate = BodyPartRate {
    plain: 2.0,
    blessed: 3.0,
};
/// `MAttackFinalizer` (chest): 1.4 / 2.
pub const BODY_PART_M_ATK: BodyPartRate = BodyPartRate {
    plain: 1.4,
    blessed: 2.0,
};
/// `PCriticalRateFinalizer`, `MCritRateFinalizer`, `PSkillCritRateFinalizer`
/// (legs): 0.34 / 0.5.
pub const BODY_PART_CRIT: BodyPartRate = BodyPartRate {
    plain: 0.34,
    blessed: 0.5,
};
/// `PAccuracyFinalizer`, `MAccuracyFinalizer` (gloves) and
/// `PEvasionRateFinalizer`, `MEvasionRateFinalizer` (head): 0.2 / 0.3.
pub const BODY_PART_ACCURACY_EVASION: BodyPartRate = BodyPartRate {
    plain: 0.2,
    blessed: 0.3,
};
/// `SpeedFinalizer` (feet): 0.6 / 1.
pub const BODY_PART_SPEED: BodyPartRate = BodyPartRate {
    plain: 0.6,
    blessed: 1.0,
};

/// `IStatFunction.calcEnchantBodyPart` for one worn piece:
///
/// ```java
/// if ((item != null) && (item.getEnchantLevel() >= 4) && (item.getTemplate().getCrystalTypePlus() == CrystalType.R))
/// {
///     value += calcEnchantBodyPartBonus(item.getEnchantLevel(), item.getTemplate().isBlessed());
/// }
/// ```
///
/// R-grade armour enchanted to +4 or more adds a small flat amount to one stat
/// per slot. The finalizers add it to the base before their stat bonus, and
/// only for a player.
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
    (r * 0.max(enchant - 3) as f64) + (r * 0.max(enchant - 6) as f64)
}

/// `ShotsBonusFinalizer`:
///
/// ```java
/// double baseValue = 1;
/// final Item weapon = player.getActiveWeaponInstance();
/// if ((weapon != null) && weapon.isEnchanted())
/// {
///     switch (weapon.getWeaponItem().getItemGrade())
///     {
///         case D: case C: baseValue += (weapon.getEnchantLevel() * 0.4) / 100; break;
///         case B: baseValue += (weapon.getEnchantLevel() * 0.7) / 100; break;
///         case A: baseValue += (weapon.getEnchantLevel() * 1.4) / 100; break;
///         case S: baseValue += (weapon.getEnchantLevel() * 1.6) / 100; break;
///     }
/// }
/// // + the active Ruby/Sapphire brooch jewel's bonus
/// return Stat.defaultValue(creature, stat, baseValue);
/// ```
///
/// A gradeless weapon gains nothing from its enchant. `Stat.SHOTS_BONUS`
/// feeds every soulshot/spiritshot term in the game. The brooch jewels only
/// reach it once item skills land, and no skill or item declares a
/// `shotBonus` modifier, so `Stat.defaultValue`'s mul/add pair is the identity.
///
/// `asPlayer()` is null for a servitor, which keeps its shots at a flat 1.
pub fn shots_bonus(crystal: CrystalType, weapon_enchant_level: i32) -> f64 {
    let per_level = match crystal.plus() {
        CrystalType::D | CrystalType::C => 0.4,
        CrystalType::B => 0.7,
        CrystalType::A => 1.4,
        CrystalType::S => 1.6,
        _ => 0.0,
    };
    1.0 + (weapon_enchant_level.max(0) as f64 * per_level) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weapon(crystal: CrystalType, body_part: i64, weapon_type: WeaponType) -> EnchantedPiece {
        EnchantedPiece {
            item_id: 1,
            crystal,
            body_part,
            weapon_type,
            immortality_weapon: false,
            enchant: 0,
        }
    }

    /// The defence tables: S and A graded apart, everything else shared, and
    /// M.Def its own table.
    #[test]
    fn defence_tables_split_s_and_a() {
        // +6: e = 6, x = 3.
        assert_eq!(
            enchant_p_def_bonus(CrystalType::S84, 6),
            7.0 * 6.0 + 14.0 * 3.0
        );
        assert_eq!(
            enchant_p_def_bonus(CrystalType::A, 6),
            4.0 * 6.0 + 5.0 * 3.0
        );
        assert_eq!(enchant_p_def_bonus(CrystalType::D, 6), 6.0 + 9.0);
        assert_eq!(
            enchant_m_def_bonus(CrystalType::S, 6),
            5.0 * 6.0 + 10.0 * 3.0
        );
        assert_eq!(
            enchant_m_def_bonus(CrystalType::A, 6),
            3.0 * 6.0 + 4.0 * 3.0
        );
        assert_eq!(enchant_m_def_bonus(CrystalType::None, 2), 2.0);
    }

    /// The attack tables by grade and hand, the Immortality flat rates and the
    /// Frost Lord term past +7.
    #[test]
    fn attack_tables_follow_essence() {
        let at = |mut p: EnchantedPiece, e| {
            p.enchant = e;
            p
        };
        let s_bow = weapon(CrystalType::S, SLOT_LR_HAND, WeaponType::Bow);
        assert_eq!(enchant_p_atk_bonus(&at(s_bow, 5)), 31.0 * 5.0 + 62.0 * 2.0);
        let s_pole = weapon(CrystalType::S, SLOT_LR_HAND, WeaponType::Pole);
        assert_eq!(enchant_p_atk_bonus(&at(s_pole, 5)), 15.0 * 5.0 + 30.0 * 2.0);
        let pistol = weapon(CrystalType::B, SLOT_LR_HAND, WeaponType::Pistols);
        assert_eq!(enchant_p_atk_bonus(&at(pistol, 4)), 8.0 * 4.0 + 8.0);
        let c_sword = weapon(CrystalType::C, 0x0080, WeaponType::Sword);
        assert_eq!(enchant_p_atk_bonus(&at(c_sword, 4)), 4.0 * 4.0 + 4.0);

        let mut immortal = weapon(CrystalType::A, SLOT_LR_HAND, WeaponType::Bow);
        immortal.immortality_weapon = true;
        assert_eq!(enchant_p_atk_bonus(&at(immortal, 3)), 128.0 * 3.0);
        immortal.weapon_type = WeaponType::Blunt;
        assert_eq!(enchant_m_atk_bonus(&at(immortal, 3)), 55.0 * 3.0);

        let mut frost = weapon(CrystalType::A, 0x0080, WeaponType::Sword);
        frost.item_id = 95725;
        // +9: 10·9 + 20·6 + 30·2.
        assert_eq!(enchant_p_atk_bonus(&at(frost, 9)), 90.0 + 120.0 + 60.0);
        assert_eq!(
            enchant_p_atk_bonus(&at(frost, 7)),
            70.0 + 80.0,
            "no frost below +8"
        );
        // M.Atk +9: 6·9 + 12·6 + 18·2.
        assert_eq!(enchant_m_atk_bonus(&at(frost, 9)), 54.0 + 72.0 + 36.0);
        assert_eq!(
            enchant_m_atk_bonus(&at(weapon(CrystalType::S80, 0, WeaponType::Sword), 4)),
            40.0 + 20.0
        );
    }

    /// `calcEnchantBodyPart`: R-grade only, +4 and up, `r·(e−3) + r·max(e−6,
    /// 0)`.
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
        // Blessed legs +7: 0.5·4 + 0.5·1.
        assert_eq!(
            body_part_enchant_bonus(CrystalType::R, true, 7, BODY_PART_CRIT),
            2.5
        );
        // R99 boots +8: 0.6·5 + 0.6·2.
        assert!(
            (body_part_enchant_bonus(CrystalType::R99, false, 8, BODY_PART_SPEED) - 4.2).abs()
                < 1e-12
        );
    }

    /// `ShotsBonusFinalizer`: the per-level rate by grade, nothing without one.
    #[test]
    fn shots_bonus_follows_the_weapon_grade() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert_eq!(shots_bonus(CrystalType::S, 0), 1.0);
        assert!(close(shots_bonus(CrystalType::D, 10), 1.04));
        assert!(close(shots_bonus(CrystalType::B, 10), 1.07));
        assert!(close(shots_bonus(CrystalType::A, 10), 1.14));
        assert!(close(shots_bonus(CrystalType::S84, 10), 1.16));
        assert_eq!(shots_bonus(CrystalType::None, 10), 1.0);
    }
}
