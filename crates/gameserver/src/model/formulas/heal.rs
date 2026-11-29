//! `calcHeal` — the healed amount, and the caster kinds that scale it.

/// Which of `Heal.instant`'s three caster tests the effector answers to. Java
/// asks `isPlayer() && isMageClass()`, `isSummon()` and `isNpc()` in that order
/// and the arms differ in *both* their `mAtkMul` and their static bonus, so a
/// single "is it a player" flag cannot stand in for the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealCaster {
    /// `isPlayer() && getClassId().isMage()`.
    PlayerMage,
    /// A player whose class is not a mage class.
    PlayerFighter,
    /// `isSummon()` — and note this one takes the shot branch **with no shot
    /// charged**, which is the only arm that does.
    Summon,
    /// A plain NPC: `isNpc()` and not a summon.
    Npc,
}

/// `handlers/effecthandlers/Heal.java` `instant()`, the shot half: the
/// `staticShotBonus + sqrt(mAtkMul * mAtk)` a non-static heal adds to its
/// power. The potion bonus before it, and `HEAL_EFFECT`/`HEAL_EFFECT_ADD`,
/// the healing-skill config multiplier, the magic crit's ×3 and the overheal
/// clamp after it, are the caller's.
///
/// ```java
/// double staticShotBonus = 0;
/// double mAtkMul = 1;
/// final double shotsBonus = effector.getStat().getValue(Stat.SHOTS_BONUS);
/// if (((sps || bss) && (effector.isPlayer() && effector.getActingPlayer().isMageClass())) || effector.isSummon())
/// {
///     staticShotBonus = skill.getMpConsume();
///     mAtkMul = bss ? 4 * shotsBonus : 2 * shotsBonus;
///     staticShotBonus *= bss ? 2.4 : 1.0;
/// }
/// else if ((sps || bss) && effector.isNpc())
/// {
///     staticShotBonus = 2.4 * skill.getMpConsume();
///     mAtkMul = 4 * shotsBonus;
/// }
/// else
/// {
///     if (weaponInst != null) mAtkMul = getCrystalType() == S84 ? 4 : getCrystalType() == S80 ? 2 : 1;
///     mAtkMul = bss ? mAtkMul * 4 : mAtkMul + 1;
/// }
/// return staticShotBonus + Math.sqrt(mAtkMul * effector.getMAtk());
/// ```
///
/// Three things separate the arms, and all three were collapsed here before:
///
/// * the **NPC** arm reaches `4 · shotsBonus` on *plain* spiritshots, where the
///   others need blessed ones, and pays `2.4 × mpConsume` unconditionally —
///   Java's comment calls it "always blessed spiritshots";
/// * the **summon** arm fires with **no shot charged at all**, so a servitor's
///   heal always takes the static bonus;
/// * the `else` arm starts `mAtkMul` at the caster's weapon grade
///   ([`weapon_grade_mul`]) and takes **no** `shotsBonus`.
///
/// Unlike the damage formulas, Salvation kept `Heal`'s shot terms
/// multiplicative (`4 * shotsBonus`).
#[allow(clippy::too_many_arguments)]
pub fn calc_heal(
    m_atk: f64,
    sps: bool,
    bss: bool,
    mp_consume: i32,
    caster: HealCaster,
    shots_bonus: f64,
    // [`weapon_grade_mul`] of the caster's active weapon.
    grade_mul: f64,
) -> f64 {
    let shot = sps || bss;
    let (static_bonus, m_atk_mul) =
        if (shot && caster == HealCaster::PlayerMage) || caster == HealCaster::Summon {
            (
                mp_consume as f64 * if bss { 2.4 } else { 1.0 },
                if bss { 4.0 } else { 2.0 } * shots_bonus,
            )
        } else if shot && caster == HealCaster::Npc {
            (2.4 * mp_consume as f64, 4.0 * shots_bonus)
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

/// `Heal`'s grade start for the `else` arm: `getCrystalType() == S84 ? 4 :
/// == S80 ? 2 : 1`, and 1 with no weapon. Essence compares the raw grade, so
/// a plain S and every R grade start at 1.
pub fn weapon_grade_mul(crystal: Option<crate::data::item_data::kinds::CrystalType>) -> f64 {
    use crate::data::item_data::kinds::CrystalType;
    match crystal {
        Some(CrystalType::S84) => 4.0,
        Some(CrystalType::S80) => 2.0,
        _ => 1.0,
    }
}

// ---------------------------------------------------------------------------
// Physical auto-attack formulas (G9). Dropped terms, all identity for the
// actors that exist (unarmed/starting-gear players without parsed item
// `<stats>`, plain monsters): soulshots (`ss = false`, `SHOTS_BONUS`),
// shield defence (`calcShldUse` needs the un-parsed shield `sDef` stat —
// always 0/no-block), ranged/dual weapon branches, `ATTACK_COUNT_MAX`
// polearm sweeps, trait/attribute/pvp-pve multipliers, `CRITICAL_DAMAGE`/
// `CRITICAL_DAMAGE_ADD` stats (base 1/0), `HitConditionBonus`'s night/rain
// terms (no game clock/weather).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::item_data::kinds::CrystalType;

    /// Heal: power 83, mAtk 50 → 83 + √100 = 93.
    #[test]
    fn heal_matches_java_formula() {
        use HealCaster::{Npc, PlayerFighter, PlayerMage, Summon};
        assert!(
            (83.0 + calc_heal(50.0, false, false, 0, PlayerMage, 1.0, 1.0) - 93.0).abs() < 1e-9
        );
        // Spiritshot on a mage caster adds the MP-consume static bonus (sqrt
        // term unchanged at ×2): 83 + 40 + √100 = 133.
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, PlayerMage, 1.0, 1.0) - 133.0).abs() < 1e-9
        );
        // Blessed spiritshot: sqrt term ×4 (√200) and static ×2.4: 83 + 96 + √200.
        assert!(
            (83.0 + calc_heal(50.0, false, true, 40, PlayerMage, 1.0, 1.0)
                - (83.0 + 96.0 + 200.0_f64.sqrt()))
            .abs()
                < 1e-9
        );

        // The three arms Java keeps apart, on the same inputs (plain
        // spiritshot, mpConsume 40, `SHOTS_BONUS` 1.03):
        // - a **fighter** falls through to the grade arm: no static bonus, ×2
        //   with an ungraded weapon (`grade + 1`), and no shots bonus at all;
        let grade_arm = 83.0 + (2.0 * 50.0f64).sqrt();
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, PlayerFighter, 1.03, 1.0) - grade_arm).abs()
                < 1e-9
        );
        //   An S80 weapon starts the arm at 2: ×3 on a plain shot, ×8
        //   blessed; S84 starts at 4.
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
        assert_eq!(weapon_grade_mul(Some(CrystalType::S)), 1.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::S80)), 2.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::S84)), 4.0);
        assert_eq!(weapon_grade_mul(Some(CrystalType::R99)), 1.0);
        // - an **NPC** gets `2.4 × mpConsume` and ×4 even on a *plain* shot;
        assert!(
            (83.0 + calc_heal(50.0, true, false, 40, Npc, 1.03, 1.0)
                - (83.0 + 96.0 + (4.0 * 1.03 * 50.0f64).sqrt()))
            .abs()
                < 1e-9
        );
        // - a **summon** takes the mage arm **with no shot charged**.
        assert!(
            (83.0 + calc_heal(50.0, false, false, 40, Summon, 1.03, 1.0)
                - (83.0 + 40.0 + (2.0 * 1.03 * 50.0f64).sqrt()))
            .abs()
                < 1e-9
        );
    }
}
