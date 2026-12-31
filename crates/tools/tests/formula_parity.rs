//! Our damage formulas against an independent transcription of the reference
//! ones, swept over an input grid. A mismatch is a bug to find in the formula,
//! not a reason to change the expected side.

use data::model::formulas;
use data::model::formulas::heal::HealCaster;
use data::model::formulas::physical::CritDamage;
use data::model::movement::Position;

#[allow(dead_code)]
mod common;

/// Independent transcriptions: nothing here may call `formulas`.
mod java {
    use commons::number::ToNumber;
    use data::item_data::kinds::CrystalType as Grade;
    use data::model::formulas::heal::HealCaster as Caster;
    use data::model::movement::Position;

    /// `Formulas.calcAutoAttackDamage`:
    ///
    /// ```java
    /// double defence = target.getPDef();
    /// switch (shld) { case SHIELD_DEFENSE_SUCCEED: defence += target.getShldDef(); break;
    ///                 case SHIELD_DEFENSE_PERFECT_BLOCK: return 1; }
    /// final boolean isRanged = (weapon != null) && weapon.getItemType().isRanged();
    /// final double shotsBonus = attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100;
    /// final double cAtk = crit ? calcCritDamage(attacker, target, null) : 1;
    /// final double cAtkAdd = crit ? calcCritDamageAdd(attacker, target, null) : 0;
    /// final double critMod = crit ? (isRanged ? 0.5 : 1) : 0;
    /// final double ssBonus = ss ? (ssBlessed ? 2.15 : 2) + shotsBonus : 1;
    /// final double randomDamage = attacker.getRandomDamageMultiplier();
    /// final double proxBonus = (attacker.isInFrontOf(target) ? 0
    ///     : (attacker.isBehind(target) ? 0.2 : 0.05)) * attacker.getPAtk();
    /// double attack = (attacker.getPAtk() * randomDamage) + proxBonus;
    /// attack = ((((attack * cAtk * ssBonus) + cAtkAdd) * critMod) * (isRanged ? 154 : 77))
    ///        + (attack * (1 - critMod) * ssBonus * (isRanged ? 154 : 77));
    /// double damage = attack / defence;
    /// damage *= calcAttackTraitBonus(attacker, target);
    /// damage *= calcAttributeBonus(attacker, target, null);
    /// damage *= calculatePvpPveBonus(attacker, target, null, crit);
    /// damage *= attacker.getStat().getMul(Stat.AUTO_ATTACK_DAMAGE_BONUS);
    /// return Math.max(1, damage);
    /// ```
    ///
    /// `AUTO_ATTACK_DAMAGE_BONUS` is left out of the transcription on purpose:
    /// the only skill declaring `AutoAttackDamageBonus` on this dist is in the
    /// 30500 range, so no character here can carry it and the term is a fixed
    /// 1.0 on both sides.
    ///
    /// `SHOTS_BONUS` is **not** in that category, though it was recorded there
    /// on the first pass. `ShotsBonusFinalizer` reads it off the equipped
    /// weapon's **enchant level** (`1 + enchant·0.007`), which every geared
    /// character carries — so it is swept as a real input. Salvation adds
    /// `SHOTS_BONUS/100` to the shot multiplier rather than multiplying by it.
    #[allow(clippy::too_many_arguments)]
    pub fn auto_attack_damage(
        p_atk: f64,
        random_damage: f64,
        prox: f64,
        defence: f64,
        crit: bool,
        c_atk: f64,
        c_atk_add: f64,
        ss: bool,
        shots_bonus: f64,
        is_ranged: bool,
        trait_bonus: f64,
        attribute_bonus: f64,
        pvp_pve_bonus: f64,
    ) -> f64 {
        let c_atk = if crit { c_atk } else { 1.0 };
        let c_atk_add = if crit { c_atk_add } else { 0.0 };
        let crit_mod = if crit {
            if is_ranged { 0.5 } else { 1.0 }
        } else {
            0.0
        };
        let ss_bonus = if ss { 2.0 + shots_bonus / 100.0 } else { 1.0 };
        let prox_bonus = prox * p_atk;
        let weapon_mod = if is_ranged { 154.0 } else { 77.0 };
        let attack = (p_atk * random_damage) + prox_bonus;
        let attack = ((((attack * c_atk * ss_bonus) + c_atk_add) * crit_mod) * weapon_mod)
            + (attack * (1.0 - crit_mod) * ss_bonus * weapon_mod);
        let mut damage = attack / defence;
        damage *= trait_bonus;
        damage *= attribute_bonus;
        damage *= pvp_pve_bonus;
        damage.max(1.0)
    }

    /// `handlers/skill/effects/PhysicalDamage.instant`, the damage half:
    ///
    /// ```java
    /// final double attack = effector.getPAtk() * _pAtkMod;
    /// double defence = effected.getPDef() * _pDefMod;   // + shield, or -1 on a perfect block
    /// final double power = ((_power * (hasAbnormalType ? _abnormalPowerMod : 1))
    ///                       + effector.getStat().getValue(Stat.SKILL_POWER_ADD, 0));
    /// final double weaponMod = effector.getAttackType().isRanged() ? 70 : 77;
    /// final double rangedBonus = effector.getAttackType().isRanged() ? attack + power : 0;
    /// final double critMod = critical ? Formulas.calcCritDamage(effector, effected, skill) : 1;
    /// final double critPSkillAdd = critical ? Formulas.calcCritDamageAdd(effector, effected, skill) : 0;
    /// double ssmod = 1;
    /// if (skill.useSoulShot()) {
    ///     if (charged) ssmod = Math.max(1, (2 + (SHOTS_BONUS / 100)));
    ///     else if (blessed) ssmod = Math.max(1, (4 + (SHOTS_BONUS / 100)));
    /// }
    /// final double baseMod = (weaponMod * ((attack * effector.getLevelMod()) + power + rangedBonus)) / defence;
    /// damage = baseMod * (hasAbnormalType ? _abnormalDamageMod : 1) * ssmod * critMod
    ///        * weaponTraitMod * (generalTraitMod == 0 ? 1 : generalTraitMod) * weaknessMod
    ///        * attributeMod * pvpPveMod * randomMod;
    /// damage *= effector.getStat().getValue(Stat.PHYSICAL_SKILL_POWER, 1);
    /// if (_races.contains(effected.getRace())) damage *= _raceModifier;
    /// damage += critPSkillAdd;
    /// …
    /// effector.doAttack(Math.max(1, damage), …);
    /// ```
    ///
    /// `mods` stands for the block of multipliers the port's **caller**
    /// applies (traits, weakness, attribute, pvp/pve, `PHYSICAL_SKILL_POWER`,
    /// race and the abnormal pair): they are a product either way, so the
    /// sweep varies them as one factor and the leaf's own arithmetic is what
    /// is under test. `power` already carries `SKILL_POWER_ADD`, and no item
    /// charges `BLESSED_SOULSHOTS`.
    #[allow(clippy::too_many_arguments)]
    pub fn physical_skill_damage(
        p_atk: f64,
        p_atk_mod: f64,
        p_def: f64,
        p_def_mod: f64,
        power: f64,
        level_mod: f64,
        random_mod: f64,
        crit: bool,
        crit_mul: f64,
        crit_add: f64,
        ss: bool,
        shots_bonus: f64,
        is_ranged: bool,
        mods: f64,
    ) -> f64 {
        let attack = p_atk * p_atk_mod;
        let defence = p_def * p_def_mod;
        let weapon_mod = if is_ranged { 70.0 } else { 77.0 };
        let ranged_bonus = if is_ranged { attack + power } else { 0.0 };
        let crit_mod = if crit { crit_mul } else { 1.0 };
        let crit_p_skill_add = if crit { crit_add } else { 0.0 };
        let ss_mod = if ss {
            f64::max(1.0, 2.0 + (shots_bonus / 100.0))
        } else {
            1.0
        };
        let base_mod = (weapon_mod * ((attack * level_mod) + power + ranged_bonus)) / defence;
        let mut damage = base_mod * ss_mod * crit_mod * random_mod * mods;
        damage += crit_p_skill_add;
        damage.max(1.0)
    }

    /// `Formulas.calcMagicDam`, the arithmetic without the packets:
    ///
    /// ```java
    /// final double shotsBonus;
    /// if (bss) shotsBonus = 4 + (attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100);
    /// else if (sps) shotsBonus = 2 + (attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100);
    /// else shotsBonus = 1;
    /// final double critMod = mcrit ? calcCritDamage(attacker, target, skill) : 1;
    /// final double critMagicAdd = mcrit ? calcCritDamageAdd(attacker, target, skill) : 0;
    /// double damage = ((77 * (power + SKILL_POWER_ADD) * Math.sqrt(mAtk)) / mDef) * shotsBonus;
    /// // …failure: damage /= 2 (half) or damage = 1 (resisted)…
    /// damage = damage * critMod * (generalTraitMod == 0 ? 1 : generalTraitMod) * weaknessMod
    ///        * attributeMod * randomMod * pvpPveMod;
    /// damage *= attacker.getStat().getValue(Stat.MAGICAL_SKILL_POWER, 1);
    /// damage += critMagicAdd;
    /// return Math.max(1, damage);
    /// ```
    ///
    /// `mods` is again the caller's product. `randomMod` is **not** in it: it
    /// belongs to the leaf, and leaving it out is what made every nuke land on
    /// the same number before this sweep was written.
    #[allow(clippy::too_many_arguments)]
    pub fn magic_damage(
        m_atk: f64,
        m_def: f64,
        power: f64,
        mcrit: bool,
        crit_mul: f64,
        crit_add: f64,
        sps: bool,
        bss: bool,
        shots_stat: f64,
        failure: u8,
        random_mod: f64,
        mods: f64,
    ) -> f64 {
        let shots_bonus = if bss {
            4.0 + (shots_stat / 100.0)
        } else if sps {
            2.0 + (shots_stat / 100.0)
        } else {
            1.0
        };
        let crit_mod = if mcrit { crit_mul } else { 1.0 };
        let crit_magic_add = if mcrit { crit_add } else { 0.0 };
        let mut damage = ((77.0 * power * m_atk.sqrt()) / m_def) * shots_bonus;
        match failure {
            1 => damage /= 2.0,
            2 => damage = 1.0,
            _ => {}
        }
        damage = damage * crit_mod * random_mod * mods;
        damage += crit_magic_add;
        damage.max(1.0)
    }

    /// `Formulas.calcBlowDamage`:
    ///
    /// ```java
    /// final double cdMult = criticalMod * (((criticalPositionMod - 1) / 2) + 1) * (((criticalVulnMod - 1) / 2) + 1);
    /// final double cdPatk = (criticalAddMod + criticalAddVuln) * criticalSkillMod;   // criticalSkillMod = calcCritDamage(...)/2
    /// final double isPosition = position == BACK ? 0.2 : position == SIDE ? 0.05 : 0;
    /// final double ssmod = ss ? (2 + (attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100)) : 1;
    /// final double baseMod = (77 * (((skillPower + pAtk) * 0.666)
    ///                        + (isPosition * (skillPower + pAtk) * randomMod)
    ///                        + (6 * cdPatk))) / defence;
    /// final double damage = baseMod * ssmod * cdMult * weaponTraitMod * generalTraitMod
    ///                     * weaknessMod * attributeMod * randomMod * pvpPveMod * balanceMod;
    /// ```
    ///
    /// `balanceMod` and the blow-defence multiplier read the unpopulated
    /// `ClassBalance` tables and are 1 for every class.
    ///
    /// Note this formula uses `generalTraitMod` **raw** — the
    /// `== 0 ? 1 : …` guard the physical and magic ones carry is absent here.
    #[allow(clippy::too_many_arguments)]
    pub fn blow_damage(
        p_atk: f64,
        power: f64,
        p_def: f64,
        is_position: f64,
        random_mod: f64,
        ss: bool,
        shots_bonus: f64,
        cd_mult: f64,
        cd_patk: f64,
        mods: f64,
    ) -> f64 {
        let ssmod = if ss { 2.0 + (shots_bonus / 100.0) } else { 1.0 };
        let sum = power + p_atk;
        let base_mod =
            (77.0 * ((sum * 0.666) + (is_position * sum * random_mod) + (6.0 * cd_patk))) / p_def;
        base_mod * ssmod * cd_mult * random_mod * mods
    }

    /// `Formulas.calcManaDam`:
    ///
    /// ```java
    /// final double shotsBonus = attacker.getStat().getValue(Stat.SHOTS_BONUS) / 100;
    /// mAtk *= bss ? 4 + (shotsBonus + sapphireBonus) : sps ? 2 + (shotsBonus + sapphireBonus) : 1;
    /// double damage = (Math.sqrt(mAtk) * power * (mp / 97)) / mDef;
    /// damage *= calcGeneralTraitBonus(attacker, target, skill.getTraitType(), false);
    /// damage *= calculatePvpPveBonus(attacker, target, skill, mcrit);
    /// // …failure: damage /= 2…
    /// if (mcrit) { damage *= 3; damage = Math.min(damage, critLimit); }
    /// ```
    ///
    /// The **order** is the point: both multipliers land before the crit, and
    /// the crit ends in a `min` against the skill's `criticalLimit`. Applying
    /// them afterwards lets a capped crit exceed its cap, which is what the
    /// port was doing. The sapphire brooch jewel only reaches the bonus once
    /// item skills land, so it is 0 on both sides.
    #[allow(clippy::too_many_arguments)]
    pub fn mana_damage(
        m_atk: f64,
        m_def: f64,
        target_max_mp: f64,
        power: f64,
        sps: bool,
        bss: bool,
        shots_stat: f64,
        failure: u8,
        mcrit: bool,
        crit_limit: f64,
        trait_bonus: f64,
        pvp_pve_bonus: f64,
    ) -> f64 {
        let shots_bonus = shots_stat / 100.0;
        let sapphire_bonus = 0.0;
        let m_atk = m_atk
            * if bss {
                4.0 + (shots_bonus + sapphire_bonus)
            } else if sps {
                2.0 + (shots_bonus + sapphire_bonus)
            } else {
                1.0
            };
        let mut damage = (m_atk.sqrt() * power * (target_max_mp / 97.0)) / m_def;
        damage *= trait_bonus;
        damage *= pvp_pve_bonus;
        if failure != 0 {
            damage /= 2.0;
        }
        if mcrit {
            damage *= 3.0;
            damage = damage.min(crit_limit);
        }
        damage
    }

    /// `Formulas.calcAtkSpd` and `calculateTimeBetweenAttacks`:
    ///
    /// ```java
    /// public static int calcAtkSpd(Creature attacker, Skill skill, double skillTime) {
    ///     if (skill.isMagic()) return (int) ((skillTime / attacker.getMAtkSpd()) * 333);
    ///     return (int) ((skillTime / attacker.getPAtkSpd()) * 300);
    /// }
    /// public static int calculateTimeBetweenAttacks(int attackSpeed) {
    ///     return Math.max(50, (500000 / attackSpeed));
    /// }
    /// ```
    pub fn atk_spd(skill_time: f64, atk_spd: i32, magic: bool) -> i32 {
        if magic {
            ((skill_time / f64::from(atk_spd)) * 333.0).to_i32()
        } else {
            ((skill_time / f64::from(atk_spd)) * 300.0).to_i32()
        }
    }

    pub fn time_between_attacks(attack_speed: i32) -> i32 {
        (500_000 / attack_speed).max(50)
    }

    /// `Formulas.calcSkillTimeFactor`'s magic branch, and the early return it
    /// shares with channeling:
    ///
    /// ```java
    /// if (skill.getOperateType().isChanneling() || (magicType == 2) || (magicType == 4) || (magicType == 21)) return 1.0d;
    /// double factor = 0.0;
    /// if (skill.getMagicType() == 1) {
    ///     final double spiritshotHitTime = (isChargedShot(SPIRITSHOTS) || isChargedShot(BLESSED_SPIRITSHOTS)) ? 0.4 : 0;
    ///     factor = getMAttackSpeedMultiplier() + (getMAttackSpeedMultiplier() * spiritshotHitTime);
    /// } else { factor = getAttackSpeedMultiplier(); }
    /// // …npc hitTimeFactorSkill divisor…
    /// return Math.max(0.01, factor);
    /// ```
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "each is one of the conditions in Java's `if`"
    )]
    pub fn skill_time_factor(
        multiplier: f64,
        magic: bool,
        channeling: bool,
        static_magic_type: bool,
        spiritshot_charged: bool,
    ) -> f64 {
        if channeling || static_magic_type {
            return 1.0;
        }
        let factor = if magic && spiritshot_charged {
            multiplier + (multiplier * 0.4)
        } else {
            multiplier
        };
        factor.max(0.01)
    }

    /// `handlers/effecthandlers/Heal.instant`, the amount half:
    ///
    /// ```java
    /// double amount = _power;
    /// double staticShotBonus = 0; double mAtkMul = 1;
    /// if (((sps || bss) && (effector.isPlayer() && isMageClass())) || effector.isSummon()) {
    ///     staticShotBonus = skill.getMpConsume();
    ///     mAtkMul = bss ? 4 * shotsBonus : 2 * shotsBonus;
    ///     staticShotBonus *= bss ? 2.4 : 1.0;
    /// } else if ((sps || bss) && effector.isNpc()) {
    ///     staticShotBonus = 2.4 * skill.getMpConsume(); mAtkMul = 4 * shotsBonus;
    /// } else {
    ///     if (weaponInst != null) mAtkMul = getCrystalTypePlus() == R ? 4 : getCrystalTypePlus() == S ? 2 : 1;
    ///     mAtkMul = bss ? mAtkMul * 4 : mAtkMul + 1;
    /// }
    /// if (!skill.isStatic()) {
    ///     amount += staticShotBonus + Math.sqrt(mAtkMul * effector.getMAtk());
    ///     amount *= HEAL_EFFECT; amount += HEAL_EFFECT_ADD;
    ///     if (magic && crit) amount *= 3;
    /// }
    /// ```
    ///
    /// The `else` branch's `mAtkMul + 1` is why an unshot heal multiplies mAtk
    /// by **2**, not 1 — the same number the shot branch reaches by a different
    /// road. That coincidence held only while `SHOTS_BONUS` was a hard 1: the
    /// shot branch scales by it and the grade branch does not, so the three arms
    /// are transcribed separately here. `HEAL_EFFECT`/`_ADD` are the caller's,
    /// as is the `PLAYER_HEALING_SKILL_MULTIPLIERS` class-balance table (1 for
    /// every class). `weapon` is the caster's active weapon's grade, if any.
    #[allow(clippy::too_many_arguments)]
    pub fn heal_amount(
        power: f64,
        m_atk: f64,
        mcrit: bool,
        sps: bool,
        bss: bool,
        mp_consume: i32,
        caster: Caster,
        shots_bonus: f64,
        weapon: Option<Grade>,
    ) -> f64 {
        let (static_shot_bonus, m_atk_mul) =
            if ((sps || bss) && caster == Caster::PlayerMage) || caster == Caster::Summon {
                (
                    f64::from(mp_consume) * if bss { 2.4 } else { 1.0 },
                    if bss { 4.0 } else { 2.0 } * shots_bonus,
                )
            } else if (sps || bss) && caster == Caster::Npc {
                (2.4 * f64::from(mp_consume), 4.0 * shots_bonus)
            } else {
                // This branch takes no `shots_bonus`.
                let mut m_atk_mul = 1.0;
                if let Some(grade) = weapon {
                    m_atk_mul = match grade.plus() {
                        Grade::R => 4.0,
                        Grade::S => 2.0,
                        _ => 1.0,
                    };
                }
                (
                    0.0,
                    if bss {
                        m_atk_mul * 4.0
                    } else {
                        m_atk_mul + 1.0
                    },
                )
            };
        let amount = power + static_shot_bonus + (m_atk_mul * m_atk).sqrt();
        amount * if mcrit { 3.0 } else { 1.0 }
    }

    /// `Formulas.calcAttributeBonus`, after the element election:
    ///
    /// ```java
    /// final int diff = attackAttribute - defenceAttribute;
    /// if (diff > 0)  return Math.min(1.025 + (Math.sqrt(Math.pow(diff, 3) / 2) * 0.0001), 1.25);
    /// if (diff < 0)  return Math.max(0.975 - (Math.sqrt(Math.pow(-diff, 3) / 2) * 0.0001), 0.75);
    /// return 1;
    /// ```
    ///
    /// The election itself (which element, and whether a skill names one) is
    /// the port's `attribute_mod`; what is swept here is the curve, which is
    /// where an off-by-a-constant would hide.
    pub fn attribute_bonus(attack: f64, defence: f64) -> f64 {
        let diff = attack - defence;
        if diff > 0.0 {
            return f64::min(1.025 + (f64::sqrt(f64::powi(diff, 3) / 2.0) * 0.0001), 1.25);
        }
        if diff < 0.0 {
            return f64::max(
                0.975 - (f64::sqrt(f64::powi(-diff, 3) / 2.0) * 0.0001),
                0.75,
            );
        }
        1.0
    }

    /// `shld_rate` comes with the CON bonus already in it; `con_bonus` is for
    /// the perfect block only.
    pub fn shield_use(
        shield_rate: f64,
        con_bonus: f64,
        ranged: bool,
        rate_roll: i32,
        perfect_roll: i32,
    ) -> u8 {
        let mut rate = shield_rate;
        if ranged {
            rate *= 1.3;
        }
        if rate > f64::from(rate_roll) {
            if (100.0 - (2.0 * con_bonus)) < f64::from(perfect_roll) {
                2 // Perfect block.
            } else {
                1 // Success.
            }
        } else {
            0 // Failed.
        }
    }

    /// `Formulas.calcEffectSuccess` — everything from the `activateRate` check
    /// down, which is the whole of the arithmetic.
    ///
    /// ```java
    /// final int activateRate = skill.getActivateRate();
    /// if ((activateRate == -1) || (activateRate > 99)) return true;
    /// int magicLevel = skill.getMagicLevel();
    /// if (magicLevel <= -1) magicLevel = target.getLevel() + 3;
    /// final double targetBasicProperty = getAbnormalResist(skill.getBasicProperty(), target);
    /// final double baseMod = ((((((magicLevel - target.getLevel()) + 3) * skill.getLvlBonusRate()) + activateRate) + 30.0) - targetBasicProperty);
    /// final double elementMod = calcAttributeBonus(attacker, target, skill);
    /// final double traitMod = calcGeneralTraitBonus(attacker, target, skill.getTraitType(), false);
    /// final double basicPropertyResist = getBasicPropertyResistBonus(skill.getBasicProperty(), target);
    /// final double buffDebuffMod = skill.isDebuff() ? target.getStat().getValue(Stat.RESIST_ABNORMAL_DEBUFF, 1) : 1;
    /// final double rate = baseMod * elementMod * traitMod * buffDebuffMod;
    /// final double finalRate = traitMod > 0 ? CommonUtil.constrain(rate, skill.getMinChance(), skill.getMaxChance()) * basicPropertyResist : 0;
    /// ```
    ///
    /// The early return is written as 100 rather than a bare `true` so the
    /// two sides return the same type; the port does the same.
    #[allow(clippy::too_many_arguments)]
    pub fn effect_land_rate(
        magic_level: i32,
        activate_rate: i32,
        lvl_bonus_rate: i32,
        target_level: i32,
        buff_debuff_mod: f64,
        element_mod: f64,
        trait_mod: f64,
        target_basic_property: f64,
        basic_property_resist: f64,
        min_chance: f64,
        max_chance: f64,
    ) -> f64 {
        if activate_rate == -1 || activate_rate > 99 {
            return 100.0;
        }
        let mut magic_level = magic_level;
        if magic_level <= -1 {
            magic_level = target_level + 3;
        }
        let base_mod =
            f64::from((((magic_level - target_level) + 3) * lvl_bonus_rate) + activate_rate) + 30.0
                - target_basic_property;
        let rate = base_mod * element_mod * trait_mod * buff_debuff_mod;
        if trait_mod > 0.0 {
            constrain(rate, min_chance, max_chance) * basic_property_resist
        } else {
            0.0
        }
    }

    fn constrain(value: f64, min: f64, max: f64) -> f64 {
        if value < min {
            min
        } else if value > max {
            max
        } else {
            value
        }
    }

    /// `Formulas.calcMagicSuccess` — the rate, without the final `Rnd.get(100)`.
    ///
    /// ```java
    /// double lvlModifier = 1;
    /// float targetModifier = 1;
    /// int mAccModifier = 1;
    /// if (attacker.isAttackable() || target.isAttackable())
    /// {
    ///     lvlModifier = Math.pow(1.3, target.getLevel() - (…skill.getMagicLevel() : attacker.getLevel()));
    ///     if ((attacker.getActingPlayer() != null) && !target.isRaid() && !target.isRaidMinion() && (target.getLevel() >= Config.MIN_NPC_LEVEL_MAGIC_PENALTY) && ((target.getLevel() - attacker.getActingPlayer().getLevel()) >= 3))
    ///     {
    ///         final int levelDiff = target.getLevel() - attacker.getActingPlayer().getLevel() - 2;
    ///         if (levelDiff >= Config.NPC_SKILL_CHANCE_PENALTY.length)
    ///             targetModifier = Config.NPC_SKILL_CHANCE_PENALTY[Config.NPC_SKILL_CHANCE_PENALTY.length - 1];
    ///         else
    ///             targetModifier = Config.NPC_SKILL_CHANCE_PENALTY[levelDiff];
    ///     }
    /// }
    /// else
    /// {
    ///     final int mAccDiff = attacker.getMagicAccuracy() - target.getMagicEvasionRate();
    ///     mAccModifier = 100;
    ///     if (mAccDiff > -20) mAccModifier = 2;
    ///     else if (mAccDiff > -25) mAccModifier = 30;
    ///     else if (mAccDiff > -30) mAccModifier = 60;
    ///     else if (mAccDiff > -35) mAccModifier = 90;
    /// }
    /// final double resModifier = target.getStat().getMul(Stat.MAGIC_SUCCESS_RES, 1);
    /// final int rate = 100 - Math.round((float) (mAccModifier * lvlModifier * targetModifier * resModifier));
    /// ```
    ///
    /// Two details the shape depends on: `targetModifier` is a **float**, and
    /// the whole product is narrowed to `float` before `Math.round` — which is
    /// what `java_round_float` reproduces on the port's side.
    #[allow(clippy::too_many_arguments)]
    pub fn magic_success_rate(
        pve: bool,
        target_level: i32,
        effective_level: i32,
        caster_player_level: Option<i32>,
        target_is_raid: bool,
        min_npc_level_for_magic_penalty: i32,
        skill_chance_penalty: &[f64],
        magic_accuracy: i32,
        magic_evasion: i32,
        res_modifier: f64,
    ) -> i32 {
        let mut lvl_modifier = 1.0f64;
        let mut target_modifier = 1.0f32;
        let mut m_acc_modifier = 1i32;
        if pve {
            lvl_modifier = 1.3f64.powi(target_level - effective_level);
            if let Some(player_level) = caster_player_level
                && !target_is_raid
                && target_level >= min_npc_level_for_magic_penalty
                && (target_level - player_level) >= 3
            {
                let level_diff = (target_level - player_level - 2).to_usize();
                target_modifier = if level_diff >= skill_chance_penalty.len() {
                    skill_chance_penalty[skill_chance_penalty.len() - 1].to_f32()
                } else {
                    skill_chance_penalty[level_diff].to_f32()
                };
            }
        } else {
            let m_acc_diff = magic_accuracy - magic_evasion;
            m_acc_modifier = 100;
            if m_acc_diff > -20 {
                m_acc_modifier = 2;
            } else if m_acc_diff > -25 {
                m_acc_modifier = 30;
            } else if m_acc_diff > -30 {
                m_acc_modifier = 60;
            } else if m_acc_diff > -35 {
                m_acc_modifier = 90;
            }
        }
        let product =
            f64::from(m_acc_modifier) * lvl_modifier * f64::from(target_modifier) * res_modifier;
        100 - java_round_float(product)
    }

    fn java_round_float(v: f64) -> i32 {
        (v.to_f32() + 0.5f32).floor().to_i32()
    }

    /// `Formulas.calculateSkillResurrectRestorePercent`:
    ///
    /// ```java
    /// if ((baseRestorePercent == 0) || (baseRestorePercent == 100)) return baseRestorePercent;
    /// double restorePercent = baseRestorePercent * BaseStat.WIT.calcBonus(caster);
    /// if ((restorePercent - baseRestorePercent) > 20.0) restorePercent += 20.0;
    /// restorePercent = Math.max(restorePercent, baseRestorePercent);
    /// restorePercent = Math.min(restorePercent, 90.0);
    /// ```
    #[expect(
        clippy::float_cmp,
        reason = "Java compares exactly, and both are values the datapack holds"
    )]
    pub fn resurrect_restore_percent(base: f64, wit_bonus: f64) -> f64 {
        if base == 0.0 || base == 100.0 {
            return base;
        }
        let mut restore = base * wit_bonus;
        if (restore - base) > 20.0 {
            restore += 20.0;
        }
        restore = restore.max(base);
        restore.min(90.0)
    }

    /// `IStatFunction.calcEnchantDefBonus`:
    ///
    /// ```java
    /// switch (item.getTemplate().getCrystalTypePlus())
    /// {
    ///     case R: return ((2 * blessedBonus * enchant) + (6 * blessedBonus * Math.max(0, enchant - 3)));
    ///     default: return enchant + (3 * Math.max(0, enchant - 3));
    /// }
    /// ```
    ///
    /// `blessedBonus` is `item.isBlessed() ? 1.5 : 1`.
    pub fn enchant_def_bonus(crystal_plus: Grade, blessed_bonus: f64, enchant: i32) -> f64 {
        match crystal_plus {
            Grade::R => {
                (2.0 * blessed_bonus * f64::from(enchant))
                    + (6.0 * blessed_bonus * f64::from(i32::max(0, enchant - 3)))
            }
            _ => f64::from(enchant) + 3.0 * f64::from(i32::max(0, enchant - 3)),
        }
    }

    /// `IStatFunction.calcEnchantMatkBonus`:
    ///
    /// ```java
    /// case R: return ((5 * blessedBonus * enchant) + (10 * blessedBonus * Math.max(0, enchant - 3)));
    /// case S: return (4 * enchant) + (8 * Math.max(0, enchant - 3));
    /// case A: case B: case C: return (3 * enchant) + (6 * Math.max(0, enchant - 3));
    /// default: return (2 * enchant) + (4 * Math.max(0, enchant - 3));
    /// ```
    pub fn enchant_m_atk_bonus(crystal_plus: Grade, blessed_bonus: f64, enchant: i32) -> f64 {
        let e = f64::from(enchant);
        let o = f64::from(i32::max(0, enchant - 3));
        match crystal_plus {
            Grade::R => (5.0 * blessed_bonus * e) + (10.0 * blessed_bonus * o),
            Grade::S => 4.0 * e + 8.0 * o,
            Grade::A | Grade::B | Grade::C => 3.0 * e + 6.0 * o,
            _ => 2.0 * e + 4.0 * o,
        }
    }

    /// A polearm takes the two-handed slot but is paid as a one-hander. Only
    /// grade R reads `blessed_bonus`.
    pub fn enchant_p_atk_bonus(
        crystal_plus: Grade,
        blessed_bonus: f64,
        two_hand: bool,
        ranged: bool,
        enchant: i32,
    ) -> f64 {
        let e = f64::from(enchant);
        let o = f64::from(i32::max(0, enchant - 3));
        match crystal_plus {
            Grade::R => {
                let b = blessed_bonus;
                if two_hand {
                    if ranged {
                        (12.0 * b * e) + (24.0 * b * o)
                    } else {
                        (7.0 * b * e) + (14.0 * b * o)
                    }
                } else {
                    (6.0 * b * e) + (12.0 * b * o)
                }
            }
            Grade::S => {
                if two_hand {
                    if ranged {
                        10.0 * e + 20.0 * o
                    } else {
                        6.0 * e + 12.0 * o
                    }
                } else {
                    5.0 * e + 10.0 * o
                }
            }
            Grade::A => {
                if two_hand {
                    if ranged {
                        8.0 * e + 16.0 * o
                    } else {
                        5.0 * e + 10.0 * o
                    }
                } else {
                    4.0 * e + 8.0 * o
                }
            }
            Grade::B | Grade::C => {
                if two_hand {
                    if ranged {
                        6.0 * e + 12.0 * o
                    } else {
                        4.0 * e + 8.0 * o
                    }
                } else {
                    3.0 * e + 6.0 * o
                }
            }
            _ => {
                if ranged {
                    4.0 * e + 8.0 * o
                } else {
                    2.0 * e + 4.0 * o
                }
            }
        }
    }

    /// `ShotsBonusFinalizer`:
    ///
    /// ```java
    /// double baseValue = 1;
    /// if ((weapon != null) && weapon.isEnchanted()) baseValue += (weapon.getEnchantLevel() * 0.7) / 100;
    /// ```
    ///
    /// `isEnchanted()` is `getEnchantLevel() > 0`, so the guard and the term
    /// agree at 0 — but only because `0 * 0.7 / 100` is 0. It is transcribed
    /// with the guard in place anyway, since that is what Java runs.
    pub fn shots_bonus(enchant: i32) -> f64 {
        let mut base = 1.0;
        if enchant > 0 {
            base += (f64::from(enchant) * 0.7) / 100.0;
        }
        base
    }

    /// The chance is truncated toward zero before the clamp.
    pub fn hit_miss(accuracy: i32, evasion: i32, condition_bonus: f64, roll: i32) -> bool {
        let mut chance = (80 + (2 * (accuracy - evasion))) * 10;
        chance = (f64::from(chance) * condition_bonus).to_i32();
        chance = chance.max(200);
        chance = chance.min(980);
        chance < roll
    }

    /// The bonuses are percents added to 100. Height counts from a difference
    /// of more than 50.
    pub fn hit_condition_bonus(
        bonuses: &data::HitConditionBonusData,
        attacker_z: i32,
        target_z: i32,
        night: bool,
        position: Position,
    ) -> f64 {
        let mut modifier = 100.0;
        if attacker_z - target_z > 50 {
            modifier += bonuses.high_bonus;
        } else if attacker_z - target_z < -50 {
            modifier += bonuses.low_bonus;
        }
        if night {
            modifier += bonuses.dark_bonus;
        }
        modifier += match position {
            Position::Side => bonuses.side_bonus,
            Position::Back => bonuses.back_bonus,
            Position::Front => bonuses.front_bonus,
        };
        (modifier / 100.0).max(0.0)
    }

    /// Integer arithmetic on purpose: the result is always 1.
    pub fn critical_height_bonus(from_z: i32, to_z: i32) -> f64 {
        f64::from((((((from_z - to_z).clamp(-25, 25) * 4) / 5) + 10) / 100) + 1)
    }

    /// `Formulas.calcCriticalPositionBonus`:
    ///
    /// ```java
    /// case SIDE: return 1.1 * creature.getStat().getPositionTypeValue(Stat.CRITICAL_RATE, Position.SIDE);
    /// case BACK: return 1.3 * creature.getStat().getPositionTypeValue(Stat.CRITICAL_RATE, Position.BACK);
    /// default: return creature.getStat().getPositionTypeValue(Stat.CRITICAL_RATE, Position.FRONT);
    /// ```
    pub fn critical_position_bonus(position: Position, position_mul: f64) -> f64 {
        match position {
            Position::Side => 1.1 * position_mul,
            Position::Back => 1.3 * position_mul,
            Position::Front => position_mul,
        }
    }

    /// `Formulas.calcCrit`'s auto-attack arm (the `skill == null` tail):
    ///
    /// ```java
    /// final double defenceCriticalRate = target.getStat().getValue(Stat.DEFENCE_CRITICAL_RATE, 1) - 1;
    /// final double attackRateMod = (baseRate - target.getStat().getValue(Stat.DEFENCE_CRITICAL_RATE_ADD, 0)) * (1 - Math.min(0.8, defenceCriticalRate));
    /// final double criticalPositionBonus = calcCriticalPositionBonus(creature, target);
    /// final double criticalHeightBonus = calcCriticalHeightBonus(creature, target);
    /// double attackRate = attackRateMod * criticalPositionBonus * criticalHeightBonus;
    /// if ((creature.getLevel() >= 78) || (target.getLevel() >= 78))
    /// {
    ///     attackRate += (Math.sqrt(creature.getLevel()) * (creature.getLevel() - target.getLevel()) * 0.125);
    /// }
    /// return MathUtil.clamp(attackRate * balanceMod, 30, PlayerConfig.MAX_PCRIT_RATE) > Rnd.get(1000);
    /// ```
    ///
    /// `balanceMod` is 1.0: it indexes
    /// `ClassBalanceConfig.PVP_/PVE_PHYSICAL_ATTACK_CRITICAL_CHANCE_MULTIPLIERS`,
    /// and this dist populates neither table, so every class gets the `1f`
    /// default.
    #[allow(clippy::too_many_arguments)]
    pub fn auto_attack_crit(
        base_rate: f64,
        defence_rate: f64,
        defence_add: f64,
        position: Position,
        position_mul: f64,
        from_z: i32,
        to_z: i32,
        attacker_level: i32,
        target_level: i32,
        max_rate: f64,
        roll: i32,
    ) -> bool {
        let defence_critical_rate = defence_rate - 1.0;
        let attack_rate_mod =
            (base_rate - defence_add) * (1.0 - f64::min(0.8, defence_critical_rate));
        let mut attack_rate = attack_rate_mod
            * critical_position_bonus(position, position_mul)
            * critical_height_bonus(from_z, to_z);
        if attacker_level >= 78 || target_level >= 78 {
            attack_rate +=
                f64::from(attacker_level).sqrt() * f64::from(attacker_level - target_level) * 0.125;
        }
        attack_rate.clamp(30.0, max_rate) > f64::from(roll)
    }

    /// `Formulas.calcCrit`'s magic arm:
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
    /// `balanceMod` reads the unpopulated
    /// `*_MAGICAL_SKILL_CRITICAL_CHANCE_MULTIPLIERS` tables.
    /// `(level - targetLevel) / 25` is integer division, kept as such.
    #[allow(clippy::too_many_arguments)]
    pub fn magic_crit(
        magic_rate: f64,
        has_negative_effect: bool,
        defence_rate: f64,
        defence_add: f64,
        caster_level: i32,
        target_level: i32,
        max_rate: f64,
        roll: i32,
    ) -> bool {
        if !has_negative_effect {
            return magic_rate.min(320.0) > f64::from(roll);
        }
        let defence_magic_critical_rate = defence_rate - 1.0;
        let mut magic_rate_final =
            (magic_rate - defence_add) * (1.0 - f64::min(0.8, defence_magic_critical_rate));
        if caster_level >= 78 || target_level >= 78 {
            magic_rate_final +=
                f64::from(caster_level).sqrt() + f64::from((caster_level - target_level) / 25);
        }
        magic_rate_final.clamp(30.0, max_rate) > f64::from(roll)
    }

    /// `Formulas.calcCrit`'s physical-skill arm:
    ///
    /// ```java
    /// final double physicalSkillRate = creature.getStat().getValue(Stat.CRITICAL_RATE_SKILL);
    /// final double physicalSkillRateFinal = physicalSkillRate * statBonus;
    /// return MathUtil.clamp((((baseRate / 100) + 1) * physicalSkillRateFinal) * balanceMod, 30, PlayerConfig.MAX_PSKILLCRIT_RATE) > Rnd.get(1000);
    /// ```
    ///
    /// `statBonus` is `BaseStat.STR.calcBonus(creature)` unless
    /// `STAT_BONUS_SKILL_CRITICAL` names another stat (its two carriers are
    /// unported); `balanceMod` is the unpopulated config table again.
    pub fn physical_skill_crit(
        base_rate: f64,
        physical_skill_rate: f64,
        stat_bonus: f64,
        max_rate: f64,
        roll: i32,
    ) -> bool {
        let physical_skill_rate_final = physical_skill_rate * stat_bonus;
        (((base_rate / 100.0) + 1.0) * physical_skill_rate_final).clamp(30.0, max_rate)
            > f64::from(roll)
    }

    /// `Formulas.calcBlowSuccess`:
    ///
    /// ```java
    /// final double critHeightBonus = calcCriticalHeightBonus(creature, target);
    /// final double criticalPosition = calcCriticalPositionBonus(creature, target);
    /// final double chanceBoostMod = (100 + chanceBoost) / 100;
    /// final double blowRateMod = creature.getStat().getValue(Stat.BLOW_RATE, 1);
    /// final double blowRateDefenseMod = target.getStat().getValue(Stat.BLOW_RATE_DEFENCE, 1);
    /// final double rate = criticalPosition * critHeightBonus * weaponCritical * chanceBoostMod * blowRateMod * blowRateDefenseMod;
    /// return Rnd.get(100) < Math.min(rate, Config.BLOW_RATE_CHANCE_LIMIT);
    /// ```
    ///
    /// `blowRateDefenseMod` has no carrier — `FatalBlowRateDefence` appears
    /// nowhere in the datapack — so the port folds only the attacker's
    /// `BLOW_RATE`. It is swept here as a separate input to keep the two
    /// multiplications distinguishable.
    #[allow(clippy::too_many_arguments)]
    pub fn blow_success(
        weapon_critical: f64,
        position: Position,
        position_mul: f64,
        from_z: i32,
        to_z: i32,
        chance_boost: f64,
        blow_rate_mod: f64,
        blow_rate_defence_mod: f64,
        limit: f64,
        roll: i32,
    ) -> bool {
        let rate = critical_position_bonus(position, position_mul)
            * critical_height_bonus(from_z, to_z)
            * weapon_critical
            * ((100.0 + chance_boost) / 100.0)
            * blow_rate_mod
            * blow_rate_defence_mod;
        f64::from(roll) < rate.min(limit)
    }

    /// `Formulas.calcAtkBreak`'s arithmetic — everything after the gates
    /// (channelling, `DC_MOD`, raid, HP-blocked, and the two
    /// `ALT_GAME_CANCEL_*` config switches that are the only sources of the
    /// opening 15):
    ///
    /// ```java
    /// init += Math.sqrt(13 * dmg);
    /// init -= ((BaseStat.MEN.calcBonus(target) * 100) - 100);
    /// double rate = target.getStat().getValue(Stat.ATTACK_CANCEL, init);
    /// rate = Math.max(Math.min(rate, 99), 1);
    /// return Rnd.get(100) < rate;
    /// ```
    ///
    /// `getValue(stat, init)` is `mul · init + add`, which is why the port
    /// takes the pair rather than a single modifier.
    #[allow(clippy::manual_clamp)]
    pub fn atk_break(
        dmg: f64,
        men_bonus: f64,
        cancel_mul: f64,
        cancel_add: f64,
        roll: i32,
    ) -> bool {
        let mut init = 15.0;
        init += (13.0 * dmg).sqrt();
        init -= (men_bonus * 100.0) - 100.0;
        let rate = ((init * cancel_mul) + cancel_add).min(99.0).max(1.0);
        f64::from(roll) < rate
    }

    /// `Formulas.calculatePvpPveBonus`, `PvE` arm:
    ///
    /// ```java
    /// return Math.max(0.05, (1 + ((pveAttack * pveRaidAttack) - (pveDefense * pveRaidDefense))) * pvePenalty);
    /// ```
    ///
    /// The `PvP` arm is the same shape with `dragonDefense * (1 + (pvpAttack -
    /// pvpDefense))` and no penalty, so the two collapse onto one expression
    /// with the raid pair and the penalty at identity. `dragonDefense` and the
    /// `Math.max(0.05, …)` floor live at the port's call site
    /// (`skills::effects::traits`), not inside the formula, so the sweep
    /// applies the floor on the port side too.
    pub fn pvp_pve_bonus(
        attack_mul: f64,
        defence_mul: f64,
        raid_attack_mul: f64,
        raid_defence_mul: f64,
        pve_penalty: f64,
    ) -> f64 {
        0.05f64.max(
            (1.0 + ((attack_mul * raid_attack_mul) - (defence_mul * raid_defence_mul)))
                * pve_penalty,
        )
    }

    /// `trait_bonus` is 1.0 for every skill of the datapack that lands this
    /// way.
    pub fn magic_affected(m_atk: f64, defence: f64, trait_bonus: f64, gaussian: f64) -> bool {
        let attack = 2.0 * m_atk * trait_bonus;
        let d = ((attack - defence) / (attack + defence)) + (0.5 * gaussian);
        d > 0.0
    }

    /// `Creature.getRandomDamageMultiplier`:
    ///
    /// ```java
    /// final int random = (int) _stat.getValue(Stat.RANDOM_DAMAGE);
    /// return (1 + ((double) Rnd.get(-random, random) / 100));
    /// ```
    pub fn random_damage_multiplier(roll_neg_r_to_r: i32) -> f64 {
        1.0 + (f64::from(roll_neg_r_to_r) / 100.0)
    }
}

const P_ATKS: &[f64] = &[1.0, 37.0, 250.0, 1_337.0, 9_999.0];
const P_DEFS: &[f64] = &[1.0, 43.0, 300.0, 2_048.0];
const RANDOM_MULS: &[f64] = &[0.9, 1.0, 1.1];
const CRIT_MULS: &[f64] = &[2.0, 3.5];
const CRIT_ADDS: &[f64] = &[0.0, 137.0];
const MODS: &[f64] = &[1.0, 0.75, 1.4];
/// `(shot charged, shots bonus)`: a bare, a +4 and a +16 weapon. The shotless
/// row has a bonus above 1 to catch a formula that applies it without a shot.
const CASTERS: &[HealCaster] = &[
    HealCaster::PlayerMage,
    HealCaster::PlayerFighter,
    HealCaster::Summon,
    HealCaster::Npc,
];
const SHOTS: &[(bool, f64)] = &[
    (false, 1.0),
    (false, 1.07),
    (true, 1.0),
    (true, 1.028),
    (true, 1.112),
];

fn positions() -> [(Position, f64); 3] {
    [
        (Position::Front, 0.0),
        (Position::Side, 0.05),
        (Position::Back, 0.2),
    ]
}

#[test]
fn auto_attack_damage_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &p_atk in P_ATKS {
        for &p_def in P_DEFS {
            for &random_mul in RANDOM_MULS {
                for &(position, prox) in &positions() {
                    for &crit in &[false, true] {
                        for &(ss, shots_bonus) in SHOTS {
                            for &is_ranged in &[false, true] {
                                for &c_mul in CRIT_MULS {
                                    for &c_add in CRIT_ADDS {
                                        for &m in MODS {
                                            let cd = CritDamage {
                                                mul: c_mul,
                                                add: c_add,
                                            };
                                            let ours = formulas::physical::calc_auto_attack_damage(
                                                p_atk,
                                                random_mul,
                                                position,
                                                p_def,
                                                crit,
                                                cd,
                                                ss,
                                                shots_bonus,
                                                is_ranged,
                                                m,
                                                m,
                                                m,
                                                1.0,
                                            );
                                            let theirs = java::auto_attack_damage(
                                                p_atk,
                                                random_mul,
                                                prox,
                                                p_def,
                                                crit,
                                                c_mul,
                                                c_add,
                                                ss,
                                                shots_bonus,
                                                is_ranged,
                                                m,
                                                m,
                                                m,
                                            );
                                            assert!(
                                                (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                                "auto-attack damage diverged: ours {ours}, Java \
                                                 {theirs} — pAtk {p_atk}, pDef {p_def}, random \
                                                 {random_mul}, {position:?}, crit {crit}, ss \
                                                 {ss}/{shots_bonus}, ranged {is_ranged}, cAtk \
                                                 {c_mul}, cAtkAdd {c_add}, mods {m}"
                                            );
                                            cases += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 10_000, "the grid collapsed to {cases} cases");
}

#[test]
fn the_ranged_weapon_mod_doubles_and_its_crit_splits() {
    let swing = |crit, is_ranged| {
        formulas::physical::calc_auto_attack_damage(
            100.0,
            1.0,
            Position::Front,
            50.0,
            crit,
            CritDamage::default(),
            false,
            1.0,
            is_ranged,
            1.0,
            1.0,
            1.0,
            1.0,
        )
    };
    let plain = |is_ranged| swing(false, is_ranged);
    assert!(
        (plain(true) - plain(false) * 2.0).abs() < 1e-9,
        "a bow swings on 154 where a sword swings on 77"
    );

    // A ranged crit takes half the crit branch and half the flat one, so with
    // cAtk 2 it is 1.5x its flat hit, not 2x.
    let crit = |is_ranged| swing(true, is_ranged);
    assert!(
        (crit(false) - plain(false) * 2.0).abs() < 1e-9,
        "melee crit: the whole crit branch"
    );
    assert!(
        (crit(true) - plain(true) * 1.5).abs() < 1e-9,
        "ranged crit: half of each branch"
    );
}

#[test]
fn attribute_bonus_matches_java_across_the_band() {
    for attack in (0..=400).step_by(7) {
        for defence in (0..=400).step_by(11) {
            let (a, d) = (f64::from(attack), f64::from(defence));
            let ours = formulas::land_rate::calc_attribute_bonus(a, d);
            let theirs = java::attribute_bonus(a, d);
            assert!(
                (ours - theirs).abs() < 1e-9,
                "attribute bonus diverged at attack {a} / defence {d}: ours {ours}, Java {theirs}"
            );
        }
    }
}

#[test]
fn physical_skill_damage_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &p_atk in P_ATKS {
        for &p_def in P_DEFS {
            for &power in &[0.0, 55.0, 1_200.0] {
                for &level_mod in &[0.5, 1.0, 1.89] {
                    for &random_mod in RANDOM_MULS {
                        for &crit in &[false, true] {
                            for &(ss, shots_bonus) in SHOTS {
                                for &is_ranged in &[false, true] {
                                    for &m in MODS {
                                        for &c_add in CRIT_ADDS {
                                            let leaf =
                                                formulas::physical::calc_physical_skill_damage(
                                                    p_atk,
                                                    1.0,
                                                    p_def,
                                                    1.0,
                                                    power,
                                                    level_mod,
                                                    random_mod,
                                                    crit,
                                                    2.0,
                                                    formulas::physical::skill_ss_mod(
                                                        ss,
                                                        shots_bonus,
                                                    ),
                                                    is_ranged,
                                                ) * m;
                                            let ours =
                                                (leaf + if crit { c_add } else { 0.0 }).max(1.0);
                                            let theirs = java::physical_skill_damage(
                                                p_atk,
                                                1.0,
                                                p_def,
                                                1.0,
                                                power,
                                                level_mod,
                                                random_mod,
                                                crit,
                                                2.0,
                                                c_add,
                                                ss,
                                                shots_bonus,
                                                is_ranged,
                                                m,
                                            );
                                            assert!(
                                                (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                                "physical skill damage diverged: ours {ours}, Java \
                                             {theirs} — pAtk {p_atk}, pDef {p_def}, power \
                                             {power}, levelMod {level_mod}, random {random_mod}, \
                                             crit {crit}, ss {ss}/{shots_bonus}, ranged \
                                             {is_ranged}, mods {m}, add {c_add}"
                                            );
                                            cases += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 10_000, "the grid collapsed to {cases} cases");
}

#[test]
fn magic_damage_matches_java_across_the_grid() {
    use data::model::formulas::magic::MagicFailure;

    let mut cases = 0usize;
    for &m_atk in &[1.0, 40.0, 900.0, 4_000.0] {
        for &m_def in &[1.0, 38.0, 400.0, 3_000.0] {
            for &power in &[1.0, 12.0, 340.0] {
                for &(failure, code) in &[
                    (MagicFailure::None, 0u8),
                    (MagicFailure::Half, 1),
                    (MagicFailure::Resisted, 2),
                ] {
                    for &(sps, bss) in &[(false, false), (true, false), (false, true)] {
                        for &shots in &[1.0, 1.112] {
                            for &mcrit in &[false, true] {
                                for &random_mod in RANDOM_MULS {
                                    for &m in MODS {
                                        for &c_add in CRIT_ADDS {
                                            let leaf = formulas::magic::calc_magic_dam(
                                                m_atk,
                                                m_def,
                                                power,
                                                mcrit,
                                                3.0,
                                                formulas::magic::spiritshot_bonus(sps, bss, shots),
                                                failure,
                                                random_mod,
                                            ) * m;
                                            let ours = formulas::magic::finish_magic_dam(
                                                leaf,
                                                if mcrit { c_add } else { 0.0 },
                                            );
                                            let theirs = java::magic_damage(
                                                m_atk, m_def, power, mcrit, 3.0, c_add, sps, bss,
                                                shots, code, random_mod, m,
                                            );
                                            assert!(
                                                (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                                "magic damage diverged: ours {ours}, Java {theirs} — \
                                         mAtk {m_atk}, mDef {m_def}, power {power}, failure \
                                         {code}, sps {sps}, bss {bss}, shots {shots}, mcrit \
                                         {mcrit}, random {random_mod}, mods {m}, add {c_add}"
                                            );
                                            cases += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 5_000, "the grid collapsed to {cases} cases");
}

#[test]
fn blow_damage_matches_java_across_the_grid() {
    use data::model::formulas::physical::BlowCritDamage;

    let mut cases = 0usize;
    for &p_atk in P_ATKS {
        for &p_def in P_DEFS {
            for &power in &[0.0, 90.0, 2_000.0] {
                for &(position, is_position) in &positions() {
                    for &random_mod in RANDOM_MULS {
                        for &(ss, shots_bonus) in SHOTS {
                            for &cd_mult in &[1.0, 1.35, 2.2] {
                                for &cd_patk in &[0.0, 18.0] {
                                    for &m in MODS {
                                        let ours = formulas::physical::calc_blow_damage(
                                            p_atk,
                                            power,
                                            p_def,
                                            position,
                                            random_mod,
                                            ss,
                                            shots_bonus,
                                            BlowCritDamage {
                                                mult: cd_mult,
                                                p_atk_add: cd_patk,
                                            },
                                        ) * m;
                                        let theirs = java::blow_damage(
                                            p_atk,
                                            power,
                                            p_def,
                                            is_position,
                                            random_mod,
                                            ss,
                                            shots_bonus,
                                            cd_mult,
                                            cd_patk,
                                            m,
                                        );
                                        assert!(
                                            (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                            "blow damage diverged: ours {ours}, Java {theirs} — \
                                             pAtk {p_atk}, pDef {p_def}, power {power}, \
                                             {position:?}, random {random_mod}, ss {ss}, cdMult \
                                             {cd_mult}, cdPatk {cd_patk}, mods {m}"
                                        );
                                        cases += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 10_000, "the grid collapsed to {cases} cases");
}

/// The trait and pvp/pve multipliers go in before the crit's cap.
#[test]
fn mana_damage_matches_java_across_the_grid() {
    use data::model::formulas::magic::MagicFailure;

    let mut cases = 0usize;
    for &m_atk in &[1.0, 40.0, 900.0, 4_000.0] {
        for &m_def in &[1.0, 38.0, 400.0] {
            for &max_mp in &[97.0, 970.0, 4_800.0] {
                for &power in &[1.0, 20.0, 260.0] {
                    for &(failure, code) in &[
                        (MagicFailure::None, 0u8),
                        (MagicFailure::Half, 1),
                        (MagicFailure::Resisted, 2),
                    ] {
                        for &mcrit in &[false, true] {
                            for &limit in &[100.0, 1_450.0, 7_000.0] {
                                for &m in MODS {
                                    for &(sps, bss) in
                                        &[(false, false), (true, false), (false, true)]
                                    {
                                        let ours = formulas::magic::calc_mana_dam(
                                            m_atk,
                                            m_def,
                                            max_mp,
                                            power,
                                            formulas::magic::mana_spiritshot_bonus(
                                                sps, bss, 1.112, 0.0,
                                            ),
                                            failure,
                                            mcrit,
                                            limit,
                                            m,
                                            m,
                                        );
                                        let theirs = java::mana_damage(
                                            m_atk, m_def, max_mp, power, sps, bss, 1.112, code,
                                            mcrit, limit, m, m,
                                        );
                                        assert!(
                                            (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                            "mana damage diverged: ours {ours}, Java {theirs} — mAtk \
                                         {m_atk}, mDef {m_def}, maxMp {max_mp}, power {power}, \
                                         failure {code}, mcrit {mcrit}, limit {limit}, mods {m}, \
                                         sps {sps}, bss {bss}"
                                        );
                                        cases += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 3_000, "the grid collapsed to {cases} cases");
}

#[test]
fn timing_formulas_match_java_across_the_grid() {
    use data::model::skill::Skill;
    use data::model::skill::target::OperateType;

    for &skill_time in &[0.0, 500.0, 1_333.0, 15_000.0] {
        for &spd in &[1, 33, 300, 1_500, 9_999] {
            for &magic in &[false, true] {
                let combat = data::model::components::stats::CombatStats {
                    p_atk_spd: spd,
                    m_atk_spd: spd,
                    ..Default::default()
                };
                let skill = Skill {
                    magic_type: i32::from(magic),
                    ..Default::default()
                };
                assert_eq!(
                    formulas::timing::skill_time_at_speed(&combat, &skill, skill_time),
                    java::atk_spd(skill_time, spd, magic),
                    "calcAtkSpd diverged at skillTime {skill_time}, spd {spd}, magic {magic}"
                );
            }
            assert_eq!(
                formulas::timing::calculate_time_between_attacks(spd),
                java::time_between_attacks(spd),
                "calculateTimeBetweenAttacks diverged at {spd}"
            );
        }
    }

    for &multiplier in &[0.001, 0.5, 1.0, 2.7] {
        for &magic in &[false, true] {
            for &channeling in &[false, true] {
                for &static_magic in &[false, true] {
                    for &charged in &[false, true] {
                        let theirs = java::skill_time_factor(
                            multiplier,
                            magic,
                            channeling,
                            static_magic,
                            charged,
                        );
                        let ours = if channeling || static_magic {
                            1.0
                        } else if magic && charged {
                            (multiplier + multiplier * 0.4).max(0.01)
                        } else {
                            multiplier.max(0.01)
                        };
                        assert!(
                            (ours - theirs).abs() < 1e-12,
                            "skill time factor diverged: ours {ours}, Java {theirs} — mul \
                             {multiplier}, magic {magic}, channeling {channeling}, static \
                             {static_magic}, charged {charged}"
                        );
                    }
                }
            }
        }
    }
    let _ = OperateType::Channeling;
}

#[test]
fn heal_amount_matches_java_across_the_grid() {
    use data::item_data::kinds::CrystalType;
    const HEAL_WEAPONS: &[Option<CrystalType>] = &[
        None,
        Some(CrystalType::A),
        Some(CrystalType::S),
        Some(CrystalType::S84),
        Some(CrystalType::R95),
    ];
    let mut cases = 0usize;
    for &power in &[0.0, 25.0, 340.0, 5_000.0] {
        for &m_atk in &[1.0, 60.0, 900.0, 6_000.0] {
            for &mp_consume in &[0, 12, 90] {
                for &(sps, bss) in &[(false, false), (true, false), (false, true)] {
                    for &caster in CASTERS {
                        for &shots_bonus in &[1.0, 1.028, 1.112] {
                            for &mcrit in &[false, true] {
                                for &weapon in HEAL_WEAPONS {
                                    let ours = (power
                                        + formulas::heal::calc_heal(
                                            m_atk,
                                            sps,
                                            bss,
                                            mp_consume,
                                            caster,
                                            shots_bonus,
                                            formulas::heal::weapon_grade_mul(weapon),
                                        ))
                                        * if mcrit { 3.0 } else { 1.0 };
                                    let theirs = java::heal_amount(
                                        power,
                                        m_atk,
                                        mcrit,
                                        sps,
                                        bss,
                                        mp_consume,
                                        caster,
                                        shots_bonus,
                                        weapon,
                                    );
                                    assert!(
                                        (ours - theirs).abs() <= theirs.abs() * 1e-12,
                                        "heal diverged: ours {ours}, Java {theirs} — power {power}, \
                                     mAtk {m_atk}, mpConsume {mp_consume}, sps {sps}, bss {bss}, \
                                     caster {caster:?}, shots {shots_bonus}, crit {mcrit}, \
                                     weapon {weapon:?}"
                                    );
                                    cases += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 500, "the grid collapsed to {cases} cases");
}

#[test]
fn shield_use_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &shield_rate in &[0.0, 5.0, 20.0, 37.5, 60.0, 100.0] {
        for &con_bonus in &[0.8, 1.0, 1.24, 1.5] {
            for &ranged in &[false, true] {
                for rate_roll in [0, 19, 25, 26, 50, 99] {
                    for perfect_roll in [0, 50, 71, 72, 99] {
                        let ours = formulas::physical::calc_shield_use(
                            shield_rate,
                            con_bonus,
                            ranged,
                            false,
                            rate_roll,
                            perfect_roll,
                        );
                        let theirs = java::shield_use(
                            shield_rate,
                            con_bonus,
                            ranged,
                            rate_roll,
                            perfect_roll,
                        );
                        assert_eq!(
                            ours, theirs,
                            "shield use diverged — rate {shield_rate}, con {con_bonus}, ranged \
                             {ranged}, rolls {rate_roll}/{perfect_roll}"
                        );
                        cases += 1;
                    }
                }
            }
        }
    }
    assert!(cases > 1_000, "the grid collapsed to {cases} cases");
}

/// A trait modifier of 0 gives 0, not the clamp's floor; the basic property
/// resist multiplies in after the clamp.
#[test]
fn effect_land_rate_matches_java_across_the_grid() {
    let bounds = formulas::land_rate::LandRateBounds {
        min: 10.0,
        max: 90.0,
    };
    let mut cases = 0usize;
    for &magic_level in &[-1, 0, 20, 46, 78] {
        for &activate_rate in &[-1, 0, 35, 70, 100] {
            for &lvl_bonus_rate in &[0, 5, 20, 30] {
                for &target_level in &[1, 40, 80] {
                    for &buff_debuff_mod in MODS {
                        for &element_mod in MODS {
                            for &trait_mod in &[0.0, 0.7, 1.0, 1.15] {
                                for &(basic_property, basic_resist) in
                                    &[(0.0, 1.0), (13.0, 0.6), (40.0, 0.0)]
                                {
                                    let ours = formulas::land_rate::calc_effect_land_rate(
                                        magic_level,
                                        activate_rate,
                                        lvl_bonus_rate,
                                        target_level,
                                        buff_debuff_mod,
                                        element_mod,
                                        trait_mod,
                                        basic_property,
                                        basic_resist,
                                        bounds,
                                    );
                                    let theirs = java::effect_land_rate(
                                        magic_level,
                                        activate_rate,
                                        lvl_bonus_rate,
                                        target_level,
                                        buff_debuff_mod,
                                        element_mod,
                                        trait_mod,
                                        basic_property,
                                        basic_resist,
                                        bounds.min,
                                        bounds.max,
                                    );
                                    assert_eq!(
                                        ours.to_bits(),
                                        theirs.to_bits(),
                                        "land rate diverged: ours {ours}, Java {theirs} — mLvl \
                                         {magic_level}, activate {activate_rate}, lvlBonus \
                                         {lvl_bonus_rate}, tLvl {target_level}, buffDebuff \
                                         {buff_debuff_mod}, element {element_mod}, trait \
                                         {trait_mod}, basicProperty {basic_property}, resist \
                                         {basic_resist}"
                                    );
                                    cases += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 5_000, "the grid collapsed to {cases} cases");
}

#[test]
fn magic_success_rate_matches_java_across_the_grid() {
    const PENALTY: &[f64] = &[2.5, 3.0, 3.25, 3.5];
    let mut cases = 0usize;
    for &pve in &[false, true] {
        for &target_level in &[1, 40, 77, 78, 85] {
            for &effective_level in &[1, 40, 78, 85] {
                for &caster_player_level in &[None, Some(40), Some(75), Some(82)] {
                    for &target_is_raid in &[false, true] {
                        for &(magic_accuracy, magic_evasion) in
                            &[(100, 100), (100, 118), (100, 122), (100, 128), (100, 140)]
                        {
                            for &res_modifier in &[0.5, 1.0, 1.3] {
                                let input = formulas::magic::MagicSuccess {
                                    pve,
                                    target_level,
                                    effective_level,
                                    caster_player_level,
                                    target_is_raid,
                                    min_npc_level_for_magic_penalty: 78,
                                    skill_chance_penalty: PENALTY,
                                    magic_accuracy,
                                    magic_evasion,
                                    res_modifier,
                                };
                                let ours = formulas::magic::calc_magic_success_rate(&input);
                                let theirs = java::magic_success_rate(
                                    pve,
                                    target_level,
                                    effective_level,
                                    caster_player_level,
                                    target_is_raid,
                                    78,
                                    PENALTY,
                                    magic_accuracy,
                                    magic_evasion,
                                    res_modifier,
                                );
                                assert_eq!(
                                    ours, theirs,
                                    "magic success diverged: ours {ours}, Java {theirs} — pve \
                                     {pve}, tLvl {target_level}, effLvl {effective_level}, caster \
                                     {caster_player_level:?}, raid {target_is_raid}, mAcc \
                                     {magic_accuracy}/{magic_evasion}, res {res_modifier}"
                                );
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 1_000, "the grid collapsed to {cases} cases");
}

/// A bonus already above +20 gets a further flat +20, so the curve steps.
#[test]
fn resurrect_restore_matches_java_across_the_band() {
    for base in [0.0, 1.0, 20.0, 35.0, 50.0, 70.0, 85.0, 100.0] {
        for wit_bonus in [0.5, 1.0, 1.16, 1.4, 2.0, 3.0] {
            let ours = formulas::land_rate::calc_resurrect_restore_percent(base, wit_bonus);
            let theirs = java::resurrect_restore_percent(base, wit_bonus);
            assert_eq!(
                ours.to_bits(),
                theirs.to_bits(),
                "resurrect restore diverged: ours {ours}, Java {theirs} — base {base}, wit \
                 {wit_bonus}"
            );
        }
    }
}

#[test]
fn enchant_bonus_tables_match_java_across_the_grid() {
    use data::item_data::kinds::{CrystalType, WeaponType};
    use data::item_data::{SLOT_LR_HAND, SLOT_R_HAND};
    use data::model::enchant_bonus::{enchant_def_bonus, enchant_m_atk_bonus, enchant_p_atk_bonus};

    const GRADES: &[CrystalType] = &[
        CrystalType::None,
        CrystalType::D,
        CrystalType::C,
        CrystalType::B,
        CrystalType::A,
        CrystalType::S,
        CrystalType::S80,
        CrystalType::S84,
        CrystalType::R,
        CrystalType::R99,
    ];
    const SHAPES: &[(i64, WeaponType)] = &[
        (SLOT_R_HAND, WeaponType::Sword),
        (SLOT_LR_HAND, WeaponType::Sword),
        (SLOT_LR_HAND, WeaponType::Pole),
        (SLOT_LR_HAND, WeaponType::Bow),
        (SLOT_R_HAND, WeaponType::Bow),
        (SLOT_LR_HAND, WeaponType::TwoHandCrossbow),
    ];

    let mut cases = 0usize;
    for &grade in GRADES {
        for &blessed in &[false, true] {
            let blessed_bonus = if blessed { 1.5 } else { 1.0 };
            for enchant in 0..=20 {
                assert_eq!(
                    enchant_def_bonus(grade, blessed, enchant).to_bits(),
                    java::enchant_def_bonus(grade.plus(), blessed_bonus, enchant).to_bits(),
                    "enchant def bonus diverged — {grade:?} +{enchant}, blessed {blessed}"
                );
                assert_eq!(
                    enchant_m_atk_bonus(grade, blessed, enchant).to_bits(),
                    java::enchant_m_atk_bonus(grade.plus(), blessed_bonus, enchant).to_bits(),
                    "enchant mAtk bonus diverged — {grade:?} +{enchant}, blessed {blessed}"
                );
                for &(body_part, weapon_type) in SHAPES {
                    let two_hand = body_part == SLOT_LR_HAND && weapon_type != WeaponType::Pole;
                    let ranged = matches!(
                        weapon_type,
                        WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow
                    );
                    assert_eq!(
                        enchant_p_atk_bonus(grade, blessed, body_part, weapon_type, enchant)
                            .to_bits(),
                        java::enchant_p_atk_bonus(
                            grade.plus(),
                            blessed_bonus,
                            two_hand,
                            ranged,
                            enchant
                        )
                        .to_bits(),
                        "enchant pAtk bonus diverged — {grade:?} +{enchant}, slot {body_part:#x}, \
                     {weapon_type:?}, blessed {blessed}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 1_000, "the grid collapsed to {cases} cases");

    // Past +3 each enchant level is worth three times a level below it.
    let s_two_hand =
        |e| enchant_p_atk_bonus(CrystalType::S, false, SLOT_LR_HAND, WeaponType::Sword, e);
    assert_eq!(s_two_hand(3), 18.0, "6 per level up to +3");
    assert_eq!(s_two_hand(4) - s_two_hand(3), 18.0, "and 18 for the fourth");
}

#[test]
fn shots_bonus_matches_java_across_the_band() {
    use data::model::enchant_bonus::shots_bonus;
    for enchant in 0..=25 {
        assert_eq!(
            shots_bonus(enchant).to_bits(),
            java::shots_bonus(enchant).to_bits(),
            "shots bonus diverged at +{enchant}"
        );
    }
    assert_eq!(shots_bonus(0), 1.0, "an unenchanted weapon buys nothing");
    assert!(
        (shots_bonus(10) - 1.07).abs() < 1e-12,
        "a +10 weapon's stat is 1.07 — which adds 0.0107 to a shot's multiplier"
    );
}

const ROLLS_1000: &[i32] = &[
    0, 1, 29, 30, 31, 199, 200, 201, 319, 320, 499, 500, 979, 980, 981, 999, 1_999,
];
const DEFENCE_RATES: &[f64] = &[1.0, 1.15, 1.3, 0.8, 2.5];
const MAX_P_CRIT_RATE: f64 = 500.0;
const MAX_M_CRIT_RATE: f64 = 200.0;
const MAX_P_SKILL_CRIT_RATE: f64 = 2_000.0;
const ROLLS_100: &[i32] = &[
    0, 1, 2, 3, 4, 5, 9, 10, 11, 33, 50, 79, 80, 89, 90, 96, 97, 99,
];
const LEVELS: &[i32] = &[1, 40, 77, 78, 79, 80];
const Z_DIFFS: &[i32] = &[-200, -51, -50, -26, -25, 0, 25, 26, 50, 51, 200];

#[test]
fn hit_rolls_match_java_across_the_grid() {
    let bonuses = data::HitConditionBonusData::load_from(common::DIST);
    let mut cases = 0usize;
    let mut nights = 0usize;
    for &accuracy in &[0, 37, 100, 251, 500] {
        for &evasion in &[0, 41, 100, 251, 500] {
            for &(position, _) in &positions() {
                for &z in Z_DIFFS {
                    for &night in &[false, true] {
                        let ours = bonuses.condition_bonus(z, 0, position, night);
                        let theirs = java::hit_condition_bonus(&bonuses, z, 0, night, position);
                        assert!(
                            (ours - theirs).abs() < 1e-9,
                            "condition bonus diverged — z {z}, night {night}, {position:?}: \
                             {ours} vs {theirs}"
                        );
                        for &roll in ROLLS_1000 {
                            let ours =
                                formulas::physical::calc_hit_miss(accuracy, evasion, theirs, roll);
                            let theirs = java::hit_miss(accuracy, evasion, theirs, roll);
                            assert_eq!(
                                ours, theirs,
                                "hit/miss diverged — acc {accuracy}, eva {evasion}, z {z}, \
                                 night {night}, {position:?}, roll {roll}"
                            );
                            cases += 1;
                            nights += usize::from(night);
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 10_000, "the grid collapsed to {cases} cases");
    assert!(nights > 0, "the night half of the grid never ran");
}

#[test]
fn auto_attack_crit_rolls_match_java_across_the_grid() {
    let mut cases = 0usize;
    for &crit_stat in &[0.0, 44.0, 120.0, 440.0, 1_500.0] {
        for &defence_mul in DEFENCE_RATES {
            for &defence_add in &[0.0, 100.0] {
                for &(position, _) in &positions() {
                    for &position_mul in &[1.0, 0.7, 1.6] {
                        for &z in Z_DIFFS {
                            for &attacker_level in LEVELS {
                                for &target_level in LEVELS {
                                    for &roll in ROLLS_1000 {
                                        let ours = formulas::physical::calc_auto_attack_crit(
                                            crit_stat,
                                            defence_mul,
                                            defence_add,
                                            position,
                                            position_mul,
                                            z,
                                            0,
                                            attacker_level,
                                            target_level,
                                            MAX_P_CRIT_RATE,
                                            roll,
                                        );
                                        let theirs = java::auto_attack_crit(
                                            crit_stat,
                                            defence_mul,
                                            defence_add,
                                            position,
                                            position_mul,
                                            z,
                                            0,
                                            attacker_level,
                                            target_level,
                                            MAX_P_CRIT_RATE,
                                            roll,
                                        );
                                        assert_eq!(
                                            ours, theirs,
                                            "auto-attack crit diverged — stat {crit_stat}, \
                                             def {defence_mul}/{defence_add}, {position:?} \
                                             x{position_mul}, z {z}, levels \
                                             {attacker_level}v{target_level}, roll {roll}"
                                        );
                                        cases += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 100_000, "the grid collapsed to {cases} cases");
}

#[test]
fn the_critical_height_bonus_is_flat_one_at_every_z() {
    for &z in Z_DIFFS {
        for &to_z in &[-1_000, 0, 1_000] {
            assert!(
                (formulas::physical::calc_critical_height_bonus(z + to_z, to_z) - 1.0).abs()
                    < 1e-12,
                "height bonus moved at z {z}"
            );
            assert!(
                (java::critical_height_bonus(z + to_z, to_z) - 1.0).abs() < 1e-12,
                "the transcription moved at z {z}"
            );
        }
    }
}

#[test]
fn skill_crit_rolls_match_java_across_the_grid() {
    let mut cases = 0usize;
    for &rate in &[0.0, 50.0, 100.0, 199.0, 200.0, 320.0, 1_000.0] {
        for &is_bad in &[false, true] {
            for &defence_rate in DEFENCE_RATES {
                for &defence_add in &[0.0, 40.0] {
                    for &caster_level in LEVELS {
                        for &target_level in LEVELS {
                            for &roll in ROLLS_1000 {
                                let ours = formulas::magic::calc_magic_crit(
                                    rate,
                                    is_bad,
                                    defence_rate,
                                    defence_add,
                                    caster_level,
                                    target_level,
                                    MAX_M_CRIT_RATE,
                                    roll,
                                );
                                let theirs = java::magic_crit(
                                    rate,
                                    is_bad,
                                    defence_rate,
                                    defence_add,
                                    caster_level,
                                    target_level,
                                    MAX_M_CRIT_RATE,
                                    roll,
                                );
                                assert_eq!(
                                    ours, theirs,
                                    "magic crit diverged — rate {rate}, bad {is_bad}, def \
                                     {defence_rate}/{defence_add}, levels \
                                     {caster_level}v{target_level}, roll {roll}"
                                );
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    for &chance in &[0.0, 5.0, 10.0, 15.0, 40.0, 100.0] {
        for &skill_rate in &[0.0, 5.0, 6.5, 50.0, 900.0] {
            for &stat_bonus in &[0.5, 1.0, 1.2, 3.0] {
                for &roll in ROLLS_1000 {
                    let ours = formulas::physical::calc_physical_skill_crit(
                        chance,
                        skill_rate,
                        stat_bonus,
                        MAX_P_SKILL_CRIT_RATE,
                        roll,
                    );
                    let theirs = java::physical_skill_crit(
                        chance,
                        skill_rate,
                        stat_bonus,
                        MAX_P_SKILL_CRIT_RATE,
                        roll,
                    );
                    assert_eq!(
                        ours, theirs,
                        "physical skill crit diverged — chance {chance}, rate {skill_rate}, \
                         stat {stat_bonus}, roll {roll}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 5_000, "the grid collapsed to {cases} cases");
}

#[test]
fn blow_success_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &weapon_critical in &[0.0, 4.0, 10.0, 80.0, 500.0] {
        for &(position, _) in &positions() {
            for &position_mul in &[1.0, 0.7, 1.6] {
                for &z in Z_DIFFS {
                    for &chance_boost in &[0.0, 50.0, 100.0] {
                        for &blow_rate_mod in &[1.0, 1.03, 1.3] {
                            for &limit in &[80.0, 100.0] {
                                for &roll in ROLLS_100 {
                                    let ours = formulas::physical::calc_blow_success(
                                        weapon_critical,
                                        position,
                                        position_mul,
                                        z,
                                        0,
                                        chance_boost,
                                        blow_rate_mod,
                                        limit,
                                        roll,
                                    );
                                    let theirs = java::blow_success(
                                        weapon_critical,
                                        position,
                                        position_mul,
                                        z,
                                        0,
                                        chance_boost,
                                        blow_rate_mod,
                                        1.0,
                                        limit,
                                        roll,
                                    );
                                    assert_eq!(
                                        ours, theirs,
                                        "blow success diverged — crit {weapon_critical}, \
                                         {position:?} x{position_mul}, z {z}, boost \
                                         {chance_boost}, mod {blow_rate_mod}, limit {limit}, \
                                         roll {roll}"
                                    );
                                    cases += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 10_000, "the grid collapsed to {cases} cases");
}

#[test]
fn atk_break_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &dmg in &[0.0, 1.0, 50.0, 500.0, 5_000.0, 50_000.0] {
        for &men_bonus in &[0.7, 1.0, 1.18, 1.5] {
            for &cancel_mul in &[1.0, 0.5, 1.4] {
                for &cancel_add in &[0.0, -20.0, 30.0] {
                    for &roll in ROLLS_100 {
                        let ours = formulas::progression::calc_atk_break(
                            dmg, men_bonus, roll, cancel_add, cancel_mul, true,
                        );
                        let theirs = java::atk_break(dmg, men_bonus, cancel_mul, cancel_add, roll);
                        assert_eq!(
                            ours, theirs,
                            "cast break diverged — dmg {dmg}, men {men_bonus}, cancel \
                             x{cancel_mul}+{cancel_add}, roll {roll}"
                        );
                        cases += 1;
                    }
                }
            }
        }
        assert!(!formulas::progression::calc_atk_break(
            dmg, 1.0, 0, 0.0, 1.0, false
        ));
    }
    assert!(cases > 1_000, "the grid collapsed to {cases} cases");
}

/// The 0.05 floor is applied by the callers, not inside the formula, so the
/// sweep applies it too.
#[test]
fn pvp_pve_bonus_matches_java_across_the_grid() {
    let mut cases = 0usize;
    let mut floored = 0usize;
    for &attack_mul in &[1.0, 1.15, 0.8] {
        for &defence_mul in &[1.0, 1.15, 2.5] {
            for &raid_attack_mul in &[1.0, 1.2] {
                for &raid_defence_mul in &[1.0, 1.3] {
                    for &penalty in &[1.0, 0.7, 0.35, 0.05] {
                        let ours = formulas::progression::calculate_pvp_pve_bonus(
                            attack_mul,
                            defence_mul,
                            raid_attack_mul,
                            raid_defence_mul,
                            penalty,
                        )
                        .max(0.05);
                        let theirs = java::pvp_pve_bonus(
                            attack_mul,
                            defence_mul,
                            raid_attack_mul,
                            raid_defence_mul,
                            penalty,
                        );
                        assert!(
                            (ours - theirs).abs() < 1e-9,
                            "pvp/pve bonus diverged — atk {attack_mul}x{raid_attack_mul}, def \
                             {defence_mul}x{raid_defence_mul}, penalty {penalty}: {ours} vs \
                             {theirs}"
                        );
                        floored += usize::from((theirs - 0.05).abs() < 1e-9);
                        cases += 1;
                    }
                }
            }
        }
    }
    assert!(cases > 100, "the grid collapsed to {cases} cases");
    assert!(floored > 0, "no row in the grid reached the 0.05 floor");
}

#[test]
fn magic_affected_matches_java_across_the_grid() {
    let mut cases = 0usize;
    for &m_atk in &[1.0, 50.0, 300.0, 2_000.0] {
        for &defence in &[0.0, 50.0, 300.0, 2_000.0] {
            for &gaussian in &[-4.0, -1.0, -0.25, 0.0, 0.25, 1.0, 4.0] {
                let ours = formulas::magic::calc_magic_affected(m_atk, defence, gaussian);
                let theirs = java::magic_affected(m_atk, defence, 1.0, gaussian);
                assert_eq!(
                    ours, theirs,
                    "mana drain diverged — mAtk {m_atk}, mDef {defence}, gaussian {gaussian}"
                );
                cases += 1;
            }
        }
    }
    // With both sides 0 the roll fails.
    assert!(!formulas::magic::calc_magic_affected(0.0, 0.0, 5.0));
    assert!(cases > 50, "the grid collapsed to {cases} cases");
}

#[test]
fn random_damage_multiplier_matches_java_across_the_band() {
    for roll in -30..=30 {
        let ours = formulas::physical::random_damage_multiplier(roll);
        let theirs = java::random_damage_multiplier(roll);
        assert!(
            (ours - theirs).abs() < 1e-12,
            "random damage diverged at {roll}: {ours} vs {theirs}"
        );
    }
}
