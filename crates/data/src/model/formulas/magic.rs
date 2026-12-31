use commons::number::ToNumber;

/// Applied before the crit multiplier, so a resisted magic crit deals 2 damage,
/// not 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MagicFailure {
    #[default]
    None,
    Half,
    Resisted,
}

/// The multiplicative body only: the caller multiplies in trait, attribute,
/// pvp/pve and skill power, then calls [`finish_magic_dam`]. `failure` applies
/// before the crit.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_magic_dam(
    m_atk: f64,
    m_def: f64,
    power: f64,
    mcrit: bool,
    crit_mul: f64,
    shots_bonus: f64,
    failure: MagicFailure,
    random_mul: f64,
) -> f64 {
    let mut damage = (77.0 * power * m_atk.sqrt() / m_def.max(1.0)) * shots_bonus;
    match failure {
        MagicFailure::None => {}
        MagicFailure::Half => damage /= 2.0,
        MagicFailure::Resisted => damage = 1.0,
    }
    damage * if mcrit { crit_mul } else { 1.0 } * random_mul
}

/// Call after every multiplier; `crit_add` is 0 without a crit.
#[must_use]
pub fn finish_magic_dam(damage: f64, crit_add: f64) -> f64 {
    (damage + crit_add).max(1.0)
}

/// The spiritshot multiplier of `calcMagicDam`:
///
/// ```java
/// if (bss) shotsBonus = 4 + (attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100);
/// else if (sps) shotsBonus = 2 + (attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100);
/// else shotsBonus = 1;
/// ```
///
/// Additive, and the stat is divided by 100 first — a +10 weapon's 1.07 adds
/// 0.0107 to the flat 2 or 4.
#[must_use]
pub fn spiritshot_bonus(sps: bool, bss: bool, shots_bonus: f64) -> f64 {
    if bss {
        4.0 + (shots_bonus / 100.0)
    } else if sps {
        2.0 + (shots_bonus / 100.0)
    } else {
        1.0
    }
}

/// Unlike [`spiritshot_bonus`] this carries the sapphire jewel;
/// `sapphire_bonus` is 0 without one.
#[must_use]
pub fn mana_spiritshot_bonus(sps: bool, bss: bool, shots_bonus: f64, sapphire_bonus: f64) -> f64 {
    let bonus = (shots_bonus / 100.0) + sapphire_bonus;
    if bss {
        4.0 + bonus
    } else if sps {
        2.0 + bonus
    } else {
        1.0
    }
}

/// The threshold is deliberately unclamped: below 0 it never lands, above 100
/// it always does.
#[must_use]
pub fn calc_probability(
    magic_level: i32,
    base_chance: i32,
    target_level: i32,
    // Subtracted before the multipliers.
    abnormal_resist: f64,
    attribute_mod: f64,
    trait_mod: f64,
    roll: i32,
) -> bool {
    let threshold = (f64::from(magic_level + base_chance - target_level) - abnormal_resist)
        * attribute_mod
        * trait_mod;
    f64::from(roll) < threshold
}

/// MP drain: scales with the target's max MP; the shot bonus goes on mAtk
/// before the square root; a crit triples, then is capped at `crit_limit`. No
/// floor of 1.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_mana_dam(
    m_atk: f64,
    m_def: f64,
    target_max_mp: f64,
    power: f64,
    shots_bonus: f64,
    failure: MagicFailure,
    mcrit: bool,
    crit_limit: f64,
    trait_bonus: f64,
    pvp_pve_bonus: f64,
) -> f64 {
    let m_atk = m_atk * shots_bonus;
    let mut damage = (m_atk.sqrt() * power * (target_max_mp / 97.0)) / m_def.max(1.0);
    // Apply before the failure halving and the crit cap: a capped crit must not
    // be scaled again.
    damage *= trait_bonus;
    damage *= pvp_pve_bonus;
    // Applied before the crit. There is no floor of 1 here, so `Resisted` and
    // `Half` both halve.
    match failure {
        MagicFailure::None => {}
        MagicFailure::Half | MagicFailure::Resisted => damage /= 2.0,
    }
    if mcrit {
        damage = (damage * 3.0).min(crit_limit);
    }
    damage
}

/// `defence` is the target's M.Def for an active harmful skill, else 0.
#[must_use]
pub fn calc_magic_affected(m_atk: f64, defence: f64, gaussian: f64) -> bool {
    let attack = 2.0 * m_atk;
    let sum = attack + defence;
    if sum <= 0.0 {
        return false;
    }
    let d = ((attack - defence) / sum) + (0.5 * gaussian);
    d > 0.0
}

/// `m_crit_rate` is per mille, `roll` 0-999. With no negative effect the rate
/// caps at 320 with no floor, else it is clamped to `[30, max_rate]`. The level
/// term applies when either side is 78+, and its `/ 25` is integer division.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_magic_crit(
    m_crit_rate: f64,
    has_negative_effect: bool,
    defence_rate: f64,
    defence_add: f64,
    caster_level: i32,
    target_level: i32,
    max_rate: f64,
    roll: i32,
) -> bool {
    if !has_negative_effect {
        return m_crit_rate.min(320.0) > f64::from(roll);
    }
    let mut rate = (m_crit_rate - defence_add) * (1.0 - (defence_rate - 1.0).min(0.8));
    if caster_level >= 78 || target_level >= 78 {
        rate += f64::from(caster_level).sqrt() + f64::from((caster_level - target_level) / 25);
    }
    rate.clamp(30.0, max_rate) > f64::from(roll)
}

#[derive(Debug, Clone)]
pub struct MagicSuccess<'a> {
    /// Either side is a monster or guard; false takes the magic accuracy
    /// branch.
    pub pve: bool,
    pub target_level: i32,
    /// The skill's magic level if that is enabled and positive, else the
    /// caster's level.
    pub effective_level: i32,
    /// `None` for an NPC caster, which skips the level penalty.
    pub caster_player_level: Option<i32>,
    pub target_is_raid: bool,
    pub min_npc_level_for_magic_penalty: i32,
    pub skill_chance_penalty: &'a [f64],
    pub magic_accuracy: i32,
    pub magic_evasion: i32,
    /// Multiplies the failure chance: above 1 the spell lands less often.
    pub res_modifier: f64,
}

/// Percent chance that the attack is not resisted; may fall below 0, which
/// means it always fails.
#[must_use]
pub fn calc_magic_success_rate(i: &MagicSuccess) -> i32 {
    let mut lvl_modifier = 1.0f64;
    let mut target_modifier = 1.0f64;
    let mut m_acc_modifier = 1i32;

    if i.pve {
        lvl_modifier = 1.3f64.powi(i.target_level - i.effective_level);

        if let Some(caster_level) = i.caster_player_level
            && !i.target_is_raid
            && i.target_level >= i.min_npc_level_for_magic_penalty
            && (i.target_level - caster_level) >= 3
            && !i.skill_chance_penalty.is_empty()
        {
            let level_diff = (i.target_level - caster_level - 2).to_usize();
            target_modifier =
                i.skill_chance_penalty[level_diff.min(i.skill_chance_penalty.len() - 1)];
        }
    } else {
        let m_acc_diff = i.magic_accuracy - i.magic_evasion;
        m_acc_modifier = if m_acc_diff > -20 {
            2
        } else if m_acc_diff > -25 {
            30
        } else if m_acc_diff > -30 {
            60
        } else if m_acc_diff > -35 {
            90
        } else {
            100
        };
    }

    100 - java_round_float(
        f64::from(m_acc_modifier) * lvl_modifier * target_modifier * i.res_modifier,
    )
}

#[must_use]
pub fn calc_magic_success(i: &MagicSuccess, roll: i32) -> bool {
    roll < calc_magic_success_rate(i)
}

/// `floor(v + 0.5)` in `f32`, not `f64::round`: both the rounding and the
/// narrowing matter.
fn java_round_float(v: f64) -> i32 {
    (v.to_f32() + 0.5f32).floor().to_i32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_dam_matches_java_formula() {
        let dam = |m_def: f64, mcrit: bool, shots: f64| {
            calc_magic_dam(
                100.0,
                m_def,
                12.0,
                mcrit,
                2.0,
                shots,
                MagicFailure::None,
                1.0,
            )
        };
        let sps = spiritshot_bonus(true, false, 1.0);
        let bss = spiritshot_bonus(false, true, 1.0);
        for (why, got, want) in [
            ("a plain hit", dam(60.0, false, 1.0), 154.0),
            ("a critical doubles it", dam(60.0, true, 1.0), 308.0),
            ("a spiritshot", dam(60.0, false, sps), 154.0 * 2.01),
            ("a blessed spiritshot", dam(60.0, false, bss), 154.0 * 4.01),
            ("mDef is floored at 1", dam(0.0, false, 1.0), 9240.0),
            ("no shot", spiritshot_bonus(false, false, 1.07), 1.0),
            (
                "blessed wins when both flags are up",
                spiritshot_bonus(true, true, 1.07),
                4.0107,
            ),
            (
                "calcManaDam adds the same SHOTS_BONUS/100",
                mana_spiritshot_bonus(true, false, 1.07, 0.0),
                2.0107,
            ),
        ] {
            assert!((got - want).abs() < 1e-9, "{why}: {got}, not {want}");
        }
    }

    #[test]
    fn magic_dam_adds_the_crit_add_and_floors_at_one() {
        assert_eq!(finish_magic_dam(100.0, 25.0), 125.0);
        assert_eq!(finish_magic_dam(0.4, 0.0), 1.0);
    }

    #[test]
    fn magic_failure_applies_before_the_crit_multiplier() {
        assert!(
            (calc_magic_dam(100.0, 60.0, 12.0, false, 2.0, 1.0, MagicFailure::Half, 1.0) - 77.0)
                .abs()
                < 1e-9
        );
        assert!(
            (calc_magic_dam(100.0, 60.0, 12.0, true, 2.0, 1.0, MagicFailure::Half, 1.0) - 154.0)
                .abs()
                < 1e-9
        );
        assert!(
            (calc_magic_dam(
                100.0,
                60.0,
                12.0,
                false,
                2.0,
                1.0,
                MagicFailure::Resisted,
                1.0
            ) - 1.0)
                .abs()
                < 1e-9
        );
        assert!(
            (calc_magic_dam(
                100.0,
                60.0,
                12.0,
                true,
                2.0,
                1.0,
                MagicFailure::Resisted,
                1.0
            ) - 2.0)
                .abs()
                < 1e-9
        );
    }

    fn pve_input(target_level: i32, effective_level: i32) -> MagicSuccess<'static> {
        MagicSuccess {
            pve: true,
            target_level,
            effective_level,
            caster_player_level: Some(effective_level),
            target_is_raid: false,
            min_npc_level_for_magic_penalty: 78,
            skill_chance_penalty: &[2.5, 3.0, 3.25, 3.5],
            magic_accuracy: 0,
            magic_evasion: 0,
            res_modifier: 1.0,
        }
    }

    /// `rate = 100 - round(1.3^levelDiff)`, rolled as `Rnd.get(100) < rate`.
    #[test]
    fn magic_success_rate_follows_the_1_3_power_curve() {
        for (target, caster, rate) in [
            (20, 40, 100),
            (40, 40, 99),
            (46, 40, 95),
            (49, 40, 89),
            (52, 40, 77),
            (55, 40, 49),
            (58, 40, -12),
        ] {
            let input = pve_input(target, caster);
            assert_eq!(
                calc_magic_success_rate(&input),
                rate,
                "{caster} on {target}"
            );
            assert!(
                !calc_magic_success(&input, rate.max(0)),
                "{caster} on {target}: a roll of the rate itself fails"
            );
            assert_eq!(
                calc_magic_success(&input, (rate - 1).max(0)),
                rate > 0,
                "{caster} on {target}: a roll one below the rate"
            );
        }
    }

    /// The table entry at `targetLevel - casterLevel - 2` applies, clamped to
    /// the last.
    #[test]
    fn magic_success_applies_the_level_78_npc_penalty() {
        for (why, target, caster, player, raid, rate) in [
            ("1.3^3 = 2.197, times 3.0 = 6.59", 78, 75, true, false, 93),
            ("a level 77 mob is below the gate", 77, 74, true, false, 98),
            ("a gap of 2 is too small: 1.3^2", 78, 76, true, false, 98),
            ("raids are exempt", 78, 75, true, true, 98),
            ("an NPC caster is exempt", 78, 75, false, false, 98),
            (
                "gap 21 reads the last entry: 247.06 times 3.5",
                99,
                78,
                true,
                false,
                -765,
            ),
        ] {
            let input = MagicSuccess {
                caster_player_level: player.then_some(caster),
                target_is_raid: raid,
                ..pve_input(target, caster)
            };
            assert_eq!(calc_magic_success_rate(&input), rate, "{why}");
        }
    }

    #[test]
    fn magic_success_pvp_uses_the_accuracy_table() {
        let mut input = pve_input(80, 40);
        input.pve = false;
        // mAccDiff 0 > -20 gives mAccModifier 2, so rate 98 despite the
        // 40-level gap.
        assert_eq!(calc_magic_success_rate(&input), 98);
        input.magic_evasion = 22;
        assert_eq!(calc_magic_success_rate(&input), 70);
        input.magic_evasion = 27;
        assert_eq!(calc_magic_success_rate(&input), 40);
        input.magic_evasion = 32;
        assert_eq!(calc_magic_success_rate(&input), 10);
        input.magic_evasion = 40;
        assert_eq!(calc_magic_success_rate(&input), 0);
    }

    #[test]
    fn magic_crit_caps_and_thresholds() {
        let roll =
            |rate: f64, bad: bool, r: i32| calc_magic_crit(rate, bad, 1.0, 0.0, 40, 40, 200.0, r);
        assert!(roll(1000.0, false, 319));
        assert!(!roll(1000.0, false, 320));
        assert!(!roll(0.0, false, 0));
        assert!(roll(1000.0, true, 199));
        assert!(!roll(1000.0, true, 200));
        assert!(roll(0.0, true, 29));
        assert!(!roll(0.0, true, 30));
    }

    /// `defence` is the target's rate and add; `levels` are the caster's and
    /// the target's.
    #[track_caller]
    fn assert_magic_crit_rate(crit_rate: f64, defence: (f64, f64), levels: (i32, i32), rate: i32) {
        let crits = |roll| {
            let (def_rate, def_add) = defence;
            calc_magic_crit(
                crit_rate, true, def_rate, def_add, levels.0, levels.1, 200.0, roll,
            )
        };
        assert!(crits(rate - 1), "{} is a crit", rate - 1);
        assert!(!crits(rate), "{rate} is none");
    }

    #[test]
    fn magic_crit_reads_the_defenders_reduction() {
        assert_magic_crit_rate(100.0, (1.5, 0.0), (40, 40), 50);
        assert_magic_crit_rate(100.0, (1.0, 20.0), (40, 40), 80);
    }

    /// The level term is `√level + (level − targetLevel) / 25`, the second half
    /// in integer division.
    #[test]
    fn magic_crit_level_term() {
        // 100 + √81 + 3/25 = 109.
        assert_magic_crit_rate(100.0, (1.0, 0.0), (81, 78), 109);
        // Only the target is 78: 100 + √40 + (−38/25 → −1) = 105.32.
        assert_magic_crit_rate(100.0, (1.0, 0.0), (40, 78), 106);
        assert_magic_crit_rate(1000.0, (1.0, 0.0), (80, 80), 200);
    }
}
