use crate::model::movement::Position;

#[must_use]
pub fn calc_hit_miss(accuracy: i32, evasion: i32, condition_bonus: f64, roll: i32) -> bool {
    let chance = f64::from((80 + (2 * (accuracy - evasion))) * 10) * condition_bonus;
    let chance = chance.clamp(200.0, 980.0);
    chance < f64::from(roll)
}

/// 10 % from the side, 30 % from the back, times `position_mul`, which applies
/// to all three positions (Focus Chance lowers the front one); 1.0 without it.
#[must_use]
pub fn calc_critical_position_bonus(position: Position, position_mul: f64) -> f64 {
    let base = match position {
        Position::Side => 1.1,
        Position::Back => 1.3,
        Position::Front => 1.0,
    };
    base * position_mul
}

/// Always 1.0 by the game's rule: the formula is integer arithmetic and
/// truncates. Do not "fix" it with floats.
#[must_use]
pub fn calc_critical_height_bonus(from_z: i32, to_z: i32) -> f64 {
    f64::from((((((from_z - to_z).clamp(-25, 25) * 4) / 5) + 10) / 100) + 1)
}

/// Rolled on the 1000 scale. `DEFENCE_CRITICAL_RATE_ADD` is subtracted first,
/// then the defender's rate strips `min(0.8, value − 1)` (below 1 it is a
/// bonus). The level term applies when either side is 78+.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_auto_attack_crit(
    crit_stat: f64,
    defence_rate: f64,
    defence_add: f64,
    position: Position,
    crit_position_mul: f64,
    from_z: i32,
    to_z: i32,
    attacker_level: i32,
    target_level: i32,
    max_rate: f64,
    roll: i32,
) -> bool {
    let attack_rate_mod = (crit_stat - defence_add) * (1.0 - (defence_rate - 1.0).min(0.8));
    let mut rate = attack_rate_mod
        * calc_critical_position_bonus(position, crit_position_mul)
        * calc_critical_height_bonus(from_z, to_z);
    if attacker_level >= 78 || target_level >= 78 {
        rate += f64::from(attacker_level).sqrt() * f64::from(attacker_level - target_level) * 0.125;
    }
    rate.clamp(30.0, max_rate) > f64::from(roll)
}

#[must_use]
pub fn random_damage_multiplier(roll_neg_r_to_r: i32) -> f64 {
    1.0 + f64::from(roll_neg_r_to_r) / 100.0
}

pub const SHIELD_NONE: u8 = 0;

pub const SHIELD_SUCCEED: u8 = 1;

pub const SHIELD_PERFECT: u8 = 2;

/// `from_behind` = outside the 120° shield arc, which cannot be blocked. The
/// rolls are 0-99.
#[must_use]
pub fn calc_shield_use(
    shield_rate: f64,
    con_bonus: f64,
    ranged: bool,
    from_behind: bool,
    rate_roll: i32,
    perfect_roll: i32,
) -> u8 {
    if shield_rate <= 0.0 || from_behind {
        return SHIELD_NONE;
    }
    let rate = if ranged {
        shield_rate * 1.3
    } else {
        shield_rate
    };
    if rate > f64::from(rate_roll) {
        if (100.0 - (2.0 * con_bonus)) < f64::from(perfect_roll) {
            SHIELD_PERFECT
        } else {
            SHIELD_SUCCEED
        }
    } else {
        SHIELD_NONE
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CritDamage {
    pub mul: f64,
    pub add: f64,
}
impl Default for CritDamage {
    fn default() -> Self {
        Self { mul: 2.0, add: 0.0 }
    }
}

/// The defender's value reduces only the bonus part (1.3 takes 30 % off it),
/// never below a fifth.
#[must_use]
pub fn crit_damage_mul(critical_damage: f64, defence_critical_damage: f64) -> f64 {
    1.0 + (critical_damage * (2.0 - defence_critical_damage).max(0.2))
}

#[must_use]
pub fn crit_damage_add(critical_damage_add: f64, defence_critical_damage_add: f64) -> f64 {
    (critical_damage_add - defence_critical_damage_add).max(0.0)
}

/// A ranged critical is half the crit branch and half the normal one. `defence`
/// includes the shield; a perfect block never reaches here.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_auto_attack_damage(
    p_atk: f64,
    random_mul: f64,
    position: Position,
    p_def: f64,
    crit: bool,
    cd: CritDamage,
    ss: bool,
    shots_bonus: f64,
    is_ranged: bool,
    trait_bonus: f64,
    attribute_bonus: f64,
    pvp_pve_bonus: f64,
    auto_attack_bonus: f64,
) -> f64 {
    let prox_bonus = match position {
        Position::Front => 0.0,
        Position::Side => 0.05,
        Position::Back => 0.2,
    } * p_atk;
    let ss_bonus = if ss { 2.0 + (shots_bonus / 100.0) } else { 1.0 };
    let weapon_mod = if is_ranged { 154.0 } else { 77.0 };
    let crit_mod = if crit {
        if is_ranged { 0.5 } else { 1.0 }
    } else {
        0.0
    };
    let attack = p_atk * random_mul + prox_bonus;
    let attack = ((((attack * cd.mul * ss_bonus) + cd.add) * crit_mod)
        + (attack * (1.0 - crit_mod) * ss_bonus))
        * weapon_mod;
    let damage = attack / p_def.max(1.0);
    (damage * trait_bonus * attribute_bonus * pvp_pve_bonus * auto_attack_bonus).max(1.0)
}

/// `base_rate` is the effect's `criticalChance`: a percentage boost to the
/// stat, not the rate. STR counts twice on purpose, in the stat and again in
/// `stat_bonus`.
#[must_use]
pub fn calc_physical_skill_crit(
    base_rate: f64,
    skill_crit_rate: f64,
    stat_bonus: f64,
    max_rate: f64,
    roll: i32,
) -> bool {
    (((base_rate / 100.0) + 1.0) * skill_crit_rate * stat_bonus).clamp(30.0, max_rate)
        > f64::from(roll)
}

/// The soulshot multiplier of the `PhysicalDamage` family (`PhysicalDamage`,
/// `EnergyDamage`, `PhysicalDamageHpLink`, `…SaveHp`, `…WeaponBonus`,
/// `PhysicalSoulDamage`):
///
/// ```java
/// if (effector.isChargedShot(ShotType.SOULSHOTS)) ssmod = Math.max(1, (2 + (SHOTS_BONUS / 100)));
/// else if (effector.isChargedShot(ShotType.BLESSED_SOULSHOTS)) ssmod = Math.max(1, (4 + (SHOTS_BONUS / 100)));
/// ```
///
/// Only the first arm is reachable: no item on this dist has a handler that
/// charges `BLESSED_SOULSHOTS`.
#[must_use]
pub fn skill_ss_mod(ss: bool, shots_bonus: f64) -> f64 {
    if ss {
        (2.0 + (shots_bonus / 100.0)).max(1.0)
    } else {
        1.0
    }
}

/// The caller multiplies in trait, attribute and pvp/pve, adds the crit damage
/// add and floors at 1; the shield is already in `p_def`. The ranged bonus term
/// takes `pAtk` without the level modifier.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_physical_skill_damage(
    p_atk: f64,
    p_atk_mod: f64,
    p_def: f64,
    p_def_mod: f64,
    power: f64,
    level_mod: f64,
    random_mul: f64,
    crit: bool,
    crit_mul: f64,
    ss_mod: f64,
    ranged: bool,
) -> f64 {
    let attack = p_atk * p_atk_mod;
    let defence = (p_def * p_def_mod).max(1.0);
    let weapon_mod = if ranged { 70.0 } else { 77.0 };
    let ranged_bonus = if ranged { attack + power } else { 0.0 };
    let crit_mod = if crit { crit_mul } else { 1.0 };
    let base_mod = (weapon_mod * ((attack * level_mod) + power + ranged_bonus)) / defence;
    (base_mod * ss_mod * crit_mod * random_mul).max(0.0)
}

#[must_use]
pub fn level_mod(level: i32) -> f64 {
    (f64::from(level) + 89.0) / 100.0
}

/// `mult` counts only half of the position and vulnerability parts; `p_atk_add`
/// goes inside the bracket (×6), so defence divides it too.
#[derive(Debug, Clone, Copy)]
pub struct BlowCritDamage {
    pub mult: f64,
    pub p_atk_add: f64,
}
impl Default for BlowCritDamage {
    fn default() -> Self {
        Self {
            mult: 1.0,
            p_atk_add: 0.0,
        }
    }
}

#[must_use]
pub fn calc_blow_damage(
    p_atk: f64,
    power: f64,
    p_def: f64,
    position: Position,
    random_mul: f64,
    ss: bool,
    shots_bonus: f64,
    cd: BlowCritDamage,
) -> f64 {
    let is_pos = match position {
        Position::Back => 0.2,
        Position::Side => 0.05,
        Position::Front => 0.0,
    };
    let sum = power + p_atk;
    let ss_mod = if ss { 2.0 + (shots_bonus / 100.0) } else { 1.0 };
    let base_mod = (77.0 * ((sum * 0.666) + (is_pos * sum * random_mul) + (6.0 * cd.p_atk_add)))
        / p_def.max(1.0);
    (base_mod * ss_mod * cd.mult * random_mul).max(0.0)
}

/// `crit_rate` is the weapon's raw `critRate` (no DEX bonus), or the template's
/// `baseCritRate` bare-handed; `roll` is 0-99.
#[must_use]
pub fn calc_blow_success(
    crit_rate: f64,
    position: Position,
    crit_position_mul: f64,
    from_z: i32,
    to_z: i32,
    chance_boost: f64,
    blow_rate_mod: f64,
    limit: f64,
    roll: i32,
) -> bool {
    let rate = calc_critical_position_bonus(position, crit_position_mul)
        * calc_critical_height_bonus(from_z, to_z)
        * crit_rate
        * ((100.0 + chance_boost) / 100.0)
        * blow_rate_mod;
    f64::from(roll) < rate.min(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_miss_thresholds_and_clamps() {
        assert!(!calc_hit_miss(50, 50, 1.0, 800));
        assert!(calc_hit_miss(50, 50, 1.0, 801));
        assert!(!calc_hit_miss(0, 500, 1.0, 199));
        assert!(calc_hit_miss(0, 500, 1.0, 201));
        assert!(calc_hit_miss(500, 0, 1.0, 981));
    }

    #[test]
    fn auto_attack_crit_rate() {
        use Position::{Back, Front};
        // `rate` is the first roll that is no crit.
        for (why, stat, def_rate, def_add, position, levels, rate) in [
            ("front, no defence", 440.0, 1.0, 0.0, Front, (40, 40), 440),
            ("floor 30, even at zero", 0.0, 1.0, 0.0, Front, (40, 40), 30),
            (
                "cap at MaxPCritRate",
                10_000.0,
                1.0,
                0.0,
                Back,
                (40, 40),
                500,
            ),
            ("back: 300 · 1.3", 300.0, 1.0, 0.0, Back, (40, 40), 390),
            ("440 · 0.7", 440.0, 1.3, 0.0, Front, (40, 40), 308),
            ("440 · 0.2", 440.0, 2.5, 0.0, Front, (40, 40), 88),
            (
                "the add first: (440 − 40) · 1",
                440.0,
                1.0,
                40.0,
                Front,
                (40, 40),
                400,
            ),
            // 440 + √80 · 10 · 0.125 = 451.18.
            ("level term", 440.0, 1.0, 0.0, Front, (80, 70), 452),
        ] {
            let (level, target_level) = levels;
            let crits = |roll| {
                calc_auto_attack_crit(
                    stat,
                    def_rate,
                    def_add,
                    position,
                    1.0,
                    0,
                    0,
                    level,
                    target_level,
                    500.0,
                    roll,
                )
            };
            assert!(crits(rate - 1), "{why}: {} is a crit", rate - 1);
            assert!(!crits(rate), "{why}: {rate} is none");
        }
    }

    #[test]
    fn auto_attack_damage_matches_java() {
        struct Swing {
            p_atk: f64,
            position: Position,
            p_def: f64,
            crit: bool,
            soulshot: Option<f64>,
            ranged: bool,
        }
        let base = || Swing {
            p_atk: 100.0,
            position: Position::Front,
            p_def: 50.0,
            crit: false,
            soulshot: None,
            ranged: false,
        };
        #[rustfmt::skip]
        let cases = [
            ("the base swing: 77 · 100 / 50", base(), 154.0),
            ("a critical doubles it", Swing { crit: true, ..base() }, 308.0),
            ("the back adds 20 % of pAtk", Swing { position: Position::Back, ..base() }, 184.8),
            ("a soulshot is 2 + SHOTS_BONUS/100", Swing { soulshot: Some(1.0), ..base() }, 154.0 * 2.01),
            ("a +10 weapon's soulshot", Swing { soulshot: Some(1.07), ..base() }, 154.0 * 2.0107),
            ("a bow's weapon mod is 154", Swing { ranged: true, ..base() }, 308.0),
            // Half the crit branch, half the flat one: (100 + 50) · 154 / 50.
            ("a ranged critical", Swing { ranged: true, crit: true, ..base() }, 462.0),
            ("never below 1", Swing { p_atk: 1.0, p_def: 10_000.0, ..base() }, 1.0),
            ("pDef floors at 1", Swing { p_def: 0.0, ..base() }, 7700.0),
        ];
        for (why, s, want) in cases {
            let got = calc_auto_attack_damage(
                s.p_atk,
                1.0,
                s.position,
                s.p_def,
                s.crit,
                CritDamage::default(),
                s.soulshot.is_some(),
                s.soulshot.unwrap_or(1.0),
                s.ranged,
                1.0,
                1.0,
                1.0,
                1.0,
            );
            assert!((got - want).abs() < 1e-9, "{why}: {got}, not {want}");
        }
    }

    #[test]
    fn shield_block_rolls() {
        assert_eq!(calc_shield_use(0.0, 1.2, false, false, 0, 0), SHIELD_NONE);
        assert_eq!(
            calc_shield_use(30.0, 1.0, false, false, 20, 50),
            SHIELD_SUCCEED
        );
        assert_eq!(
            calc_shield_use(30.0, 1.0, false, false, 40, 50),
            SHIELD_NONE
        );
        assert_eq!(calc_shield_use(90.0, 1.0, false, true, 0, 0), SHIELD_NONE);
        assert_eq!(
            calc_shield_use(90.0, 1.0, false, false, 0, 99),
            SHIELD_PERFECT
        );
        assert_eq!(
            calc_shield_use(90.0, 1.0, false, false, 0, 98),
            SHIELD_SUCCEED
        );
        assert_eq!(
            calc_shield_use(30.0, 1.0, true, false, 35, 50),
            SHIELD_SUCCEED
        );
    }

    /// 77·((100·1.29) + 50) / 60 = 229.833.
    #[test]
    fn physical_skill_damage_matches_java() {
        let lm = level_mod(40);
        let base = calc_physical_skill_damage(
            100.0, 1.0, 60.0, 1.0, 50.0, lm, 1.0, false, 2.0, 1.0, false,
        );
        assert!((base - (77.0 * ((100.0 * 1.29) + 50.0) / 60.0)).abs() < 1e-9);
        assert!(
            (calc_physical_skill_damage(
                100.0, 1.0, 60.0, 1.0, 50.0, lm, 1.0, true, 2.0, 1.0, false,
            ) - base * 2.0)
                .abs()
                < 1e-9
        );
        assert!(
            (calc_physical_skill_damage(
                100.0,
                1.0,
                60.0,
                1.0,
                50.0,
                lm,
                1.0,
                false,
                2.0,
                skill_ss_mod(true, 1.0),
                false,
            ) - base * 2.01)
                .abs()
                < 1e-9
        );
        assert!(
            (calc_physical_skill_damage(
                100.0, 1.0, 60.0, 1.0, 50.0, lm, 1.1, false, 2.0, 1.0, false,
            ) - base * 1.1)
                .abs()
                < 1e-9
        );
        assert!(
            calc_physical_skill_damage(
                100.0, 1.0, 0.0, 0.0, 50.0, lm, 1.0, false, 2.0, 1.0, false,
            )
            .is_finite()
        );
    }

    /// 70·((100·1.29) + 50 + 100 + 50) / 60: the level modifier applies only to
    /// the first term.
    #[test]
    fn ranged_physical_skill_damage_adds_its_bonus_term() {
        let lm = level_mod(40);
        let melee = calc_physical_skill_damage(
            100.0, 1.0, 60.0, 1.0, 50.0, lm, 1.0, false, 2.0, 1.0, false,
        );
        let ranged =
            calc_physical_skill_damage(100.0, 1.0, 60.0, 1.0, 50.0, lm, 1.0, false, 2.0, 1.0, true);
        assert!((ranged - (70.0 * ((100.0 * 1.29) + 50.0 + 100.0 + 50.0) / 60.0)).abs() < 1e-9);
        assert!(
            ranged > melee,
            "the bonus term outweighs the smaller weaponMod: {ranged} vs {melee}"
        );
        assert!((ranged - melee * 70.0 / 77.0).abs() > 1.0);
    }

    #[test]
    fn physical_skill_crit_rate_and_clamps() {
        assert!(calc_physical_skill_crit(50.0, 200.0, 1.5, 2000.0, 449));
        assert!(!calc_physical_skill_crit(50.0, 200.0, 1.5, 2000.0, 450));
        // 5 × 1.3 in the stat, × 1.3 again, × 1.1 = 9.3, under the 30 floor.
        assert!(calc_physical_skill_crit(10.0, 6.5, 1.3, 2000.0, 29));
        assert!(!calc_physical_skill_crit(10.0, 6.5, 1.3, 2000.0, 30));
        assert!(!calc_physical_skill_crit(100.0, 1000.0, 1.0, 400.0, 400));
        assert!(calc_physical_skill_crit(100.0, 1000.0, 1.0, 400.0, 399));
    }

    #[test]
    fn skill_soulshot_mod_is_additive() {
        assert_eq!(skill_ss_mod(false, 1.07), 1.0);
        assert!((skill_ss_mod(true, 1.0) - 2.01).abs() < 1e-12);
        assert!((skill_ss_mod(true, 1.07) - 2.0107).abs() < 1e-12);
    }

    #[test]
    fn crit_damage_terms() {
        assert_eq!(crit_damage_mul(1.0, 1.0), 2.0);
        assert!((crit_damage_mul(1.3, 1.0) - 2.3).abs() < 1e-12);
        assert!((crit_damage_mul(1.0, 1.3) - 1.7).abs() < 1e-12);
        assert!((crit_damage_mul(1.0, 5.0) - 1.2).abs() < 1e-12);
        assert!((crit_damage_mul(1.0, 0.5) - 2.5).abs() < 1e-12);
        assert_eq!(crit_damage_add(300.0, 100.0), 200.0);
        assert_eq!(crit_damage_add(100.0, 300.0), 0.0);
    }

    #[test]
    fn blow_damage_matches_java() {
        let front = calc_blow_damage(
            100.0,
            50.0,
            60.0,
            Position::Front,
            1.0,
            false,
            1.0,
            BlowCritDamage::default(),
        );
        assert!((front - (77.0 * (150.0 * 0.666) / 60.0)).abs() < 1e-9);
        let back = calc_blow_damage(
            100.0,
            50.0,
            60.0,
            Position::Back,
            1.0,
            false,
            1.0,
            BlowCritDamage::default(),
        );
        assert!((back - (77.0 * ((150.0 * 0.666) + (0.2 * 150.0)) / 60.0)).abs() < 1e-9);
        assert!(
            (calc_blow_damage(
                100.0,
                50.0,
                60.0,
                Position::Front,
                1.0,
                true,
                1.0,
                BlowCritDamage::default(),
            ) - front * 2.01)
                .abs()
                < 1e-9
        );
        assert!(
            calc_blow_damage(
                100.0,
                50.0,
                0.0,
                Position::Front,
                1.0,
                false,
                1.0,
                BlowCritDamage::default(),
            )
            .is_finite()
        );
    }

    #[test]
    fn blow_success_rate_cap_and_threshold() {
        for (why, crit_rate, boost, blow_rate, limit, last) in [
            ("the bare critical rate: 10", 10.0, 0.0, 1.0, 100.0, 9),
            (
                "chanceBoost 100 doubles it: 20",
                10.0,
                100.0,
                1.0,
                100.0,
                19,
            ),
            ("BLOW_RATE 1.03: 10.3", 10.0, 0.0, 1.03, 100.0, 10),
            ("capped at the limit", 10_000.0, 0.0, 1.0, 80.0, 79),
        ] {
            let lands = |roll: i32| {
                calc_blow_success(
                    crit_rate,
                    Position::Front,
                    1.0,
                    0,
                    0,
                    boost,
                    blow_rate,
                    limit,
                    roll,
                )
            };
            assert!(lands(last), "{why}: roll {last} lands");
            assert!(!lands(last + 1), "{why}: roll {} does not", last + 1);
        }
    }
}
