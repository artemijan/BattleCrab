//! The magic path: `calcMagicDam`, the magic-crit roll, and the
//! `calcMagicSuccess` land check for an offensive magic skill.

use commons::unsigned::ToUnsigned;

/// The outcome of `calcMagicDam`'s `ALT_GAME_MAGICFAILURES` block — how a
/// failed [`calc_magic_success`] roll reshapes the damage. Rolled by the
/// caller (it needs the RNG and sends the system messages) and handed to
/// [`calc_magic_dam`] so the adjustment lands at Java's point in the formula:
/// *before* the crit multiplier, which is why a resisted magic crit deals 2
/// damage rather than 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MagicFailure {
    /// The spell landed (or `MagicFailures = False`).
    #[default]
    None,
    /// First roll failed, second succeeded — `damage /= 2`.
    Half,
    /// Both rolls failed — `damage = 1`.
    Resisted,
}

/// `Formulas.calcMagicDam` (the `77 * power * sqrt(mAtk) / mDef` MDAM
/// formula). `mcrit` multiplies the damage by `calcCritDamage`'s magic branch
/// (`1 + MAGIC_CRITICAL_DAMAGE · max(0.2, 2 − DEFENCE_MAGIC_CRITICAL_DAMAGE)`,
/// 2 with no stats). `shots_bonus` is [`spiritshot_bonus`], applied to the
/// base magic damage.
///
/// This is the multiplicative body only. Java then multiplies in the trait,
/// attribute, pvp/pve and `MAGICAL_SKILL_POWER` terms, adds
/// `calcCritDamageAdd` on a crit and returns `max(1, damage)` — the caller
/// does those, in that order, through [`finish_magic_dam`].
///
/// `failure` is the `ALT_GAME_MAGICFAILURES` verdict. Java mutates `damage`
/// inside the failure block and only then multiplies by `critMod` and the
/// trait/attribute/random/pvpPve mods, so the halving and the `damage = 1`
/// floor are applied here *ahead* of `mcrit`. (The trait and attribute mods are
/// real and applied by the caller; only random/pvpPve are still identities.)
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
    // `damage * critMod * … * randomMod * …` — the spread is Java's, and it
    // applies to a nuke exactly as it does to a swing: a mage's own
    // `randomDamage` (10 on every class template) makes the same cast land
    // anywhere in ±10 %.
    damage * if mcrit { crit_mul } else { 1.0 } * random_mul
}

/// `calcMagicDam`'s tail, after every multiplier: `damage += critMagicAdd;
/// return Math.max(1, damage);` — `crit_add` is `calcCritDamageAdd`'s magic
/// branch, already zero when the cast did not crit.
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

/// `calcManaDam`'s spiritshot multiplier on mAtk, which carries the sapphire
/// jewel where [`spiritshot_bonus`] does not:
///
/// ```java
/// final double shotsBonus = attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100;
/// double sapphireBonus = attacker.isPlayer() && (activeShappireJewel != null) ? jewel.getBonus() : 0;
/// mAtk *= bss ? 4 + (shotsBonus + sapphireBonus) : sps ? 2 + (shotsBonus + sapphireBonus) : 1;
/// ```
///
/// `sapphire_bonus` is the attacker's worn sapphire's, 0 without one.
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

/// `Formulas.calcProbability` — the chance gate on `Confuse`/`RandomizeHate`.
///
/// ```java
/// return Rnd.get(100) < (((skill.getMagicLevel() + baseChance) - target.getLevel()
///        - getAbnormalResist(...)) * calcAttributeBonus(...) * calcGeneralTraitBonus(...));
/// ```
///
/// The level term is the heart of it: a target far above the skill's level
/// shrugs it off, and the threshold is **unclamped**, so it can go negative
/// (never lands) or above 100 (always lands) exactly as Java's comparison does.
///
/// `attribute_mod` and `trait_mod` are `calcAttributeBonus` and
/// `calcGeneralTraitBonus(…, ignoreResistance = false)`. Both used to be 1.0
/// for every actor this port modelled, and this function said so — that stopped
/// being true when the attribute and trait tables landed, so they are passed in
/// now rather than assumed.
///
/// Java's `Double.isNaN(baseChance)` branch is unreachable here — the parser
/// defaults a missing `<chance>` to 100.
#[must_use]
pub fn calc_probability(
    magic_level: i32,
    base_chance: i32,
    target_level: i32,
    // `getAbnormalResist(skill.getBasicProperty(), target)` — the target's
    // `ABNORMAL_RESIST_PHYSICAL`/`_MAGICAL`, **subtracted inside the
    // parenthesis** before either multiplier. The same stat
    // `calc_effect_land_rate` already reads; this formula had been ignoring
    // it, so a target whose abnormal resistance holds off a stun took a
    // Confuse at full rate.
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

/// `Formulas.calcManaDam` — the MP-drain damage formula, which is *not* the
/// HP one: `(sqrt(mAtk) * power * (targetMaxMp / 97)) / mDef`.
///
/// Note the target's **max MP** is a direct multiplier, so the same nuke drains
/// far more from a high-MP mage than from a fighter. `shots_bonus` is
/// [`mana_spiritshot_bonus`], applied to `mAtk` *before* the square root
/// (unlike [`calc_magic_dam`], where it scales the finished damage).
///
/// A magic crit triples the result and then **clamps to `crit_limit`** — a
/// per-skill cap (1600 on Aura Sink / Seal of Gloom, 7000 on Mana Burn / Mana
/// Storm) with no equivalent anywhere in the HP formulas.
///
/// Unlike `calcMagicDam`, Salvation's `calcManaDam` has no `max(1, …)` floor
/// and no crit add.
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
    // Java applies both of these **here**, ahead of the failure halving and
    // the crit clamp — and the clamp is the reason the order is not free:
    // `min(damage · 3, criticalLimit)` after the multipliers is not the same
    // as multiplying a clamped value afterwards. The dist ships real limits
    // (1450, 1600, 7000), so a crit that binds one would have been let past
    // it. The trait bonus is read with `ignoreResistance = false` here, unlike
    // every other damage formula.
    damage *= trait_bonus;
    damage *= pvp_pve_bonus;
    // The `ALT_GAME_MAGICFAILURES` block, applied at Java's point in the
    // formula — before the crit, like `calc_magic_dam`. Java has no
    // `damage = 1` floor on the full-resist branch here, only the halving,
    // so `Resisted` and `Half` do the same thing: ported as written.
    match failure {
        MagicFailure::None => {}
        MagicFailure::Half | MagicFailure::Resisted => damage /= 2.0,
    }
    if mcrit {
        damage = (damage * 3.0).min(crit_limit);
    }
    damage
}

/// `Formulas.calcMagicAffected` — the drain's own landing roll, separate from
/// the `calcMagicSuccess` resist check.
///
/// ```java
/// double defence = (skill.isActive() && skill.isBad()) ? target.getMDef() : 0;
/// double attack  = 2 * actor.getMAtk() * traitBonus;      // traitBonus 1 here
/// double d = (attack - defence) / (attack + defence) + 0.5 * Rnd.nextGaussian();
/// return d > 0;
/// ```
///
/// So it is a *noisy* mAtk-vs-mDef comparison: with equal attack and defence
/// the deterministic term is 0 and the coin flip is even; a large mAtk edge
/// pushes it toward certainty without ever quite reaching it.
///
/// `gaussian` is supplied by the caller (`World::roll_gaussian`) to keep this
/// function pure. `defence` is passed as 0 for a skill that is not both active
/// and bad, matching the Java branch.
#[must_use]
pub fn calc_magic_affected(m_atk: f64, defence: f64, gaussian: f64) -> bool {
    let attack = 2.0 * m_atk;
    let sum = attack + defence;
    // Java would divide by zero here for a 0-mAtk actor and get NaN, which
    // compares false; guard explicitly rather than relying on that.
    if sum <= 0.0 {
        return false;
    }
    let d = ((attack - defence) / sum) + (0.5 * gaussian);
    d > 0.0
}

/// `Formulas.calcCrit`'s magic branch:
///
/// ```java
/// final double magicRate = creature.getStat().getValue(Stat.MAGIC_CRITICAL_RATE);
/// if ((target == null) || !skill.hasNegativeEffect()) return Math.min(magicRate, 320) > Rnd.get(1000);
/// final double defenceMagicCriticalRate = target.getStat().getValue(Stat.DEFENCE_MAGIC_CRITICAL_RATE, 1) - 1;
/// double magicRateFinal = (magicRate - target.getStat().getValue(Stat.DEFENCE_MAGIC_CRITICAL_RATE_ADD, 0)) * (1 - Math.min(0.8, defenceMagicCriticalRate));
/// if ((creature.getLevel() >= 78) || (target.getLevel() >= 78))
/// {
///     magicRateFinal += Math.sqrt(creature.getLevel()) + ((creature.getLevel() - target.getLevel()) / 25);
/// }
/// return MathUtil.clamp(magicRateFinal * balanceMod, 30, PlayerConfig.MAX_MCRIT_RATE) > Rnd.get(1000);
/// ```
///
/// `m_crit_rate` is the per-mille `CombatStats::m_crit_hit`; `roll` is
/// `Rnd.get(1000)`. A skill with no negative effect still caps at 320‰ with
/// no floor. A negative one is clamped to `[30, MaxMCritRate]` — so even a
/// caster with no crit rate at all lands 3 % — and the level term fires when
/// **either** side is 78 or over (Interlude needed both).
///
/// The defender's `DEFENCE_MAGIC_CRITICAL_RATE` reduces the rate by
/// `min(0.8, value − 1)`, and `_ADD` is subtracted first. The balance
/// multipliers are 1.0 (the dist leaves the tables unpopulated).
///
/// Java's `(creature.getLevel() - target.getLevel()) / 25` is **integer**
/// division; it is written out rather than dropped.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calc_magic_crit(
    m_crit_rate: f64,
    has_negative_effect: bool,
    // `target.getValue(DEFENCE_MAGIC_CRITICAL_RATE, 1)` — `1 · mul + add`.
    defence_rate: f64,
    // `target.getValue(DEFENCE_MAGIC_CRITICAL_RATE_ADD, 0)`.
    defence_add: f64,
    caster_level: i32,
    target_level: i32,
    // `PlayerConfig.MAX_MCRIT_RATE` (`MaxMCritRate`, 200).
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

/// Inputs to [`calc_magic_success_rate`] — one field per term of Java's
/// `Formulas.calcMagicSuccess`, resolved from the world at the call site.
#[derive(Debug, Clone)]
pub struct MagicSuccess<'a> {
    /// Java `attacker.isAttackable() || target.isAttackable()` — true when
    /// either side is a monster/guard, i.e. any `PvE` cast. Selects the
    /// level-difference branch; false takes the magic-accuracy branch.
    pub pve: bool,
    pub target_level: i32,
    /// `skill.magicLevel` when `CalculateMagicSuccessBySkillMagicLevel` is on
    /// (dist default) and the skill has a positive magic level, else the
    /// caster's level.
    pub effective_level: i32,
    /// `attacker.getActingPlayer()`'s level — `None` when the caster is an NPC,
    /// which skips the NPC skill-chance penalty entirely (Java's null check).
    pub caster_player_level: Option<i32>,
    /// `target.isRaid() || target.isRaidMinion()` — raids are exempt from the
    /// level-78 skill-chance penalty.
    pub target_is_raid: bool,
    /// `MinNPCLevelForMagicPenalty` (78 on this dist).
    pub min_npc_level_for_magic_penalty: i32,
    /// `SkillChancePenaltyForLvLDifferences` (`2.5, 3.0, 3.25, 3.5`).
    pub skill_chance_penalty: &'a [f64],
    /// `attacker.getMagicAccuracy()` / `target.getMagicEvasionRate()` — read
    /// only on the non-PvE branch.
    pub magic_accuracy: i32,
    pub magic_evasion: i32,
    /// The target's `Stat.MAGIC_SUCCESS_RES` multiplier (Java's `resModifier`,
    /// `getMul(..., 1)`), applied to the whole failure term — so a value above
    /// 1 makes the attacker *less* likely to land the spell.
    pub res_modifier: f64,
}

/// `Formulas.calcMagicSuccess` — the percent chance (may fall below 0, meaning
/// "always fails") that a magic attack is not resisted.
///
/// `PvE` branch: `lvlModifier = 1.3^(targetLevel - effectiveLevel)`, so the
/// penalty compounds fast — a 9-level gap already costs ~10 points and an
/// 18-level gap drives the rate to 0. On top of that, targets at
/// `MinNPCLevelForMagicPenalty` or above that outlevel the *caster* by 3+
/// multiply the failure term by `SkillChancePenaltyForLvLDifferences`.
///
/// `PvP` branch: a step table on `magicAccuracy - magicEvasion`.
///
/// Java's `resModifier` is `getMul(MAGIC_SUCCESS_RES, 1)`, applied to the whole
/// failure term.
///
/// **Correction:** this was previously documented as fixed at 1.0 on this dist,
/// on the grounds that the only two items touching `magicSuccRes` (10207/10208,
/// the enhanced shirts) declare it in a `<stats>` block that Java parses into an
/// *additive* func `getMul` never sees. That is true of the items — but it
/// overlooked **skills**: Anti Magic 146 and M. Def. 147 grant the stat through
/// `ResistDDMagic`, an `AbstractStatPercentEffect`, which merges
/// *multiplicatively* and so is exactly what `getMul` reads.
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

/// `Rnd.get(100) < rate` — `roll` is 0-99.
#[must_use]
pub fn calc_magic_success(i: &MagicSuccess, roll: i32) -> bool {
    roll < calc_magic_success_rate(i)
}

/// Java `Math.round(float)`, which is `(int) floor(a + 0.5f)` — *not* Rust's
/// `f64::round` (half away from zero). The distinction only shows on exact
/// `.5` values, but the narrowing to `f32` first matters too: `1.3^n` grows
/// past `f32::MAX` around n = 330, where both languages saturate the cast to
/// `Integer.MAX_VALUE` / `i32::MAX`.
fn java_round_float(v: f64) -> i32 {
    ((v as f32) + 0.5f32).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// power 12, mAtk 100, mDef 60: 77·12·√100/60 = 154.0; magic crit doubles
    /// it.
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
        // Spiritshot: ×(2 + SHOTS_BONUS/100); blessed: ×(4 + SHOTS_BONUS/100).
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

    /// `calcMagicDam`'s tail: `damage += critMagicAdd; return Math.max(1,
    /// damage);`.
    #[test]
    fn magic_dam_adds_the_crit_add_and_floors_at_one() {
        assert_eq!(finish_magic_dam(100.0, 25.0), 125.0);
        assert_eq!(finish_magic_dam(0.4, 0.0), 1.0);
    }

    /// Java applies the `MagicFailures` adjustment to the *base* damage and only
    /// then multiplies by `critMod` — so a resisted crit lands on 2, not 1, and
    /// a halved crit keeps the full ×2.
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

    /// A `PvE` cast with no level gap and no level-78 penalty: `1.3^0 = 1`, so
    /// `rate = 100 - 1 = 99`.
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
    /// The curve is the whole reason a nuke on a far-higher-level mob has to
    /// fail: by +18 levels the rate is negative and no roll is under it.
    #[test]
    fn magic_success_rate_follows_the_1_3_power_curve() {
        for (target, caster, rate) in [
            (20, 40, 100), // casting down is free: 1.3^-20 rounds to 0
            (40, 40, 99),
            (46, 40, 95),  // 1.3^6  = 4.83
            (49, 40, 89),  // 1.3^9  = 10.6
            (52, 40, 77),  // 1.3^12 = 23.3
            (55, 40, 49),  // 1.3^15 = 51.2
            (58, 40, -12), // 1.3^18 = 112.5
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

    /// `MinNPCLevelForMagicPenalty` (78): a target of that level or more, 3+
    /// levels above the *player* casting on it, multiplies the failure term by
    /// the table entry at `targetLevel - casterLevel - 2`, clamped to the last.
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

    /// `PvP` (neither side an `Attackable`) takes the magic-accuracy step table
    /// instead; the level gap is irrelevant there.
    #[test]
    fn magic_success_pvp_uses_the_accuracy_table() {
        let mut input = pve_input(80, 40);
        input.pve = false;
        // mAccDiff 0 > -20 → mAccModifier 2 → rate 98, despite the 40-level gap.
        assert_eq!(calc_magic_success_rate(&input), 98);
        input.magic_evasion = 22; // diff -22 → 30
        assert_eq!(calc_magic_success_rate(&input), 70);
        input.magic_evasion = 27; // diff -27 → 60
        assert_eq!(calc_magic_success_rate(&input), 40);
        input.magic_evasion = 32; // diff -32 → 90
        assert_eq!(calc_magic_success_rate(&input), 10);
        input.magic_evasion = 40; // diff -40 → 100
        assert_eq!(calc_magic_success_rate(&input), 0);
    }

    /// A skill with no negative effect caps at 320 with no floor; a negative
    /// one is clamped to `[30, MaxMCritRate]`. The comparison is strict
    /// (`rate > roll`).
    #[test]
    fn magic_crit_caps_and_thresholds() {
        let roll =
            |rate: f64, bad: bool, r: i32| calc_magic_crit(rate, bad, 1.0, 0.0, 40, 40, 200.0, r);
        assert!(roll(1000.0, false, 319));
        assert!(!roll(1000.0, false, 320));
        assert!(!roll(0.0, false, 0));
        assert!(roll(1000.0, true, 199));
        assert!(!roll(1000.0, true, 200));
        // The 30 floor: a caster with no crit rate still lands 3 %.
        assert!(roll(0.0, true, 29));
        assert!(!roll(0.0, true, 30));
    }

    /// A negative skill of a caster with `crit_rate` crits on every roll below
    /// `rate` and on none from there up. `defence` is the target's rate and add,
    /// `levels` the caster's and the target's.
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

    /// The defender's `DEFENCE_MAGIC_CRITICAL_RATE` strips `min(0.8, value −
    /// 1)` after `_ADD` is subtracted.
    #[test]
    fn magic_crit_reads_the_defenders_reduction() {
        // 100 · (1 − 0.5) = 50.
        assert_magic_crit_rate(100.0, (1.5, 0.0), (40, 40), 50);
        // (100 − 20) · 1 = 80.
        assert_magic_crit_rate(100.0, (1.0, 20.0), (40, 40), 80);
    }

    /// The level term fires when **either** side is 78+: `+ √level + (level −
    /// targetLevel) / 25`, the second half in Java's truncating integer
    /// division.
    #[test]
    fn magic_crit_level_term() {
        // 100 + √81 + 3/25 = 109.
        assert_magic_crit_rate(100.0, (1.0, 0.0), (81, 78), 109);
        // Only the target is 78: 100 + √40 + (−38/25 → −1) = 105.32.
        assert_magic_crit_rate(100.0, (1.0, 0.0), (40, 78), 106);
        // The cap still binds: 1000 at level 80 stays 200.
        assert_magic_crit_rate(1000.0, (1.0, 0.0), (80, 80), 200);
    }
}
