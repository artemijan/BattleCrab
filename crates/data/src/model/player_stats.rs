use crate::GameData;
use crate::player_template::PlayerTemplate;
use commons::number::ToNumber;

use super::Player;
use super::components::stats::{BaseStats, CombatStats, Speeds, StatModifiers};
use super::inventory::Inventory;
use super::stat_finalize::{
    add_high_level_steps, finalize, finalize_def, finalize_speed, validate,
};
use super::stats::{BaseStat, Stat};

struct EquippedBonuses {
    weapon_p_atk: Option<f64>,
    weapon_m_atk: Option<f64>,
    weapon_p_atk_spd: Option<f64>,
    weapon_crit: Option<f64>,
    weapon_atk_range: Option<i32>,
    weapon_random_dmg: Option<i32>,
    p_def: f64,
    m_def: f64,
    accuracy: f64,
    magic_accuracy: f64,
    evasion: f64,
    magic_evasion: f64,
    /// Summed over every piece: armor adds to the class base, a weapon does not
    /// replace it.
    m_crit: f64,
    /// `body_p_atk` and `body_m_atk` count the chest twice.
    body_p_atk: f64,
    body_m_atk: f64,
    body_crit: f64,
    body_accuracy: f64,
    body_evasion: f64,
    body_speed: f64,
    /// Naked defense of the occupied slots, subtracted so worn gear replaces
    /// the class base instead of stacking on it.
    p_def_slot_sub: f64,
    m_def_slot_sub: f64,
    /// Kept apart from `p_def`/`weapon_p_atk`: added before the stat bonus and
    /// level mod.
    enchant_p_atk: f64,
    enchant_m_atk: f64,
    enchant_p_def: f64,
    enchant_m_def: f64,
    shots_bonus: f64,
}

/// Hand-written because `shots_bonus` must default to 1; a derived 0.0 would
/// remove every soulshot's damage bonus.
impl Default for EquippedBonuses {
    fn default() -> Self {
        Self {
            weapon_p_atk: None,
            weapon_m_atk: None,
            weapon_p_atk_spd: None,
            weapon_crit: None,
            weapon_atk_range: None,
            weapon_random_dmg: None,
            p_def: 0.0,
            m_def: 0.0,
            accuracy: 0.0,
            magic_accuracy: 0.0,
            evasion: 0.0,
            magic_evasion: 0.0,
            m_crit: 0.0,
            body_p_atk: 0.0,
            body_m_atk: 0.0,
            body_crit: 0.0,
            body_accuracy: 0.0,
            body_evasion: 0.0,
            body_speed: 0.0,
            p_def_slot_sub: 0.0,
            m_def_slot_sub: 0.0,
            enchant_p_atk: 0.0,
            enchant_m_atk: 0.0,
            enchant_p_def: 0.0,
            enchant_m_def: 0.0,
            shots_bonus: 1.0,
        }
    }
}

impl EquippedBonuses {
    fn from_inventory(
        inventory: &Inventory,
        data: &GameData,
        t: &PlayerTemplate,
        tf: Option<&crate::transform_data::TransformTemplate>,
        mage_caster: bool,
    ) -> Self {
        use crate::model::inventory::PaperdollSlot;
        let mut eq = EquippedBonuses::default();

        // The pDef legs slot also counts as occupied when a full-armor chest
        // covers the legs.
        let occupied = |slot: PaperdollSlot| inventory.paperdoll_item(slot).is_some();
        let slot_def = |slot: PaperdollSlot| {
            f64::from(
                tf.and_then(|tt| tt.base_def_by_slot.get(&(slot as usize)).copied())
                    .unwrap_or_else(|| t.base_def_by_slot(slot as usize)),
            )
        };
        let chest_is_full_armor = inventory
            .paperdoll_item(PaperdollSlot::Chest)
            .and_then(|it| data.item_data.get(it.item_id))
            .is_some_and(|tpl| tpl.body_part == crate::item_data::SLOT_FULL_ARMOR);
        for slot in [
            PaperdollSlot::Chest,
            PaperdollSlot::Head,
            PaperdollSlot::Feet,
            PaperdollSlot::Gloves,
            PaperdollSlot::Under,
            PaperdollSlot::Cloak,
            PaperdollSlot::Hair,
        ] {
            if occupied(slot) {
                eq.p_def_slot_sub += slot_def(slot);
            }
        }
        if occupied(PaperdollSlot::Legs) || chest_is_full_armor {
            eq.p_def_slot_sub += slot_def(PaperdollSlot::Legs);
        }
        for slot in [
            PaperdollSlot::LFinger,
            PaperdollSlot::RFinger,
            PaperdollSlot::LEar,
            PaperdollSlot::REar,
            PaperdollSlot::Neck,
        ] {
            if occupied(slot) {
                eq.m_def_slot_sub += slot_def(slot);
            }
        }

        if let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand) {
            eq.shots_bonus = crate::model::enchant_bonus::shots_bonus(weapon.enchant_level);
        }
        let jewel = if mage_caster {
            crate::model::brooch_jewel::active_sapphire(inventory)
        } else {
            crate::model::brooch_jewel::active_ruby(inventory)
        };
        eq.shots_bonus += jewel.map_or(0.0, |j| j.bonus);

        for item in inventory
            .equipped_items()
            .into_iter()
            .filter(|i| i.enchant_level > 0)
        {
            use crate::model::enchant_bonus::{
                enchant_bonus_applies, enchant_def_bonus, enchant_m_atk_bonus, enchant_p_atk_bonus,
            };

            let Some(tpl) = data.item_data.get(item.item_id) else {
                continue;
            };
            let declares = |stat: Stat| {
                data.item_data
                    .item_stats(item.item_id)
                    .is_some_and(|st| st.bonuses.iter().any(|&(s, v)| s == stat && v > 0.0))
            };
            let body_part = tpl.body_part;
            if tpl.kind == crate::item_data::kinds::ItemKind::Weapon
                && enchant_bonus_applies(body_part, declares(Stat::PhysicalAttack), false)
            {
                eq.enchant_p_atk += enchant_p_atk_bonus(
                    tpl.crystal_type,
                    tpl.blessed,
                    body_part,
                    data.item_data.weapon_type(item.item_id),
                    item.enchant_level,
                );
            }
            if enchant_bonus_applies(body_part, declares(Stat::MagicalAttack), false) {
                eq.enchant_m_atk +=
                    enchant_m_atk_bonus(tpl.crystal_type, tpl.blessed, item.enchant_level);
            }
            if enchant_bonus_applies(body_part, declares(Stat::PhysicalDefence), true) {
                eq.enchant_p_def +=
                    enchant_def_bonus(tpl.crystal_type, tpl.blessed, item.enchant_level);
            }
            if enchant_bonus_applies(body_part, declares(Stat::MagicalDefence), true) {
                eq.enchant_m_def +=
                    enchant_def_bonus(tpl.crystal_type, tpl.blessed, item.enchant_level);
            }
        }

        if let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand)
            && let Some(stats) = data.item_data.item_stats(weapon.item_id)
        {
            for &(stat, val) in &stats.bonuses {
                match stat {
                    Stat::PhysicalAttack => eq.weapon_p_atk = Some(val),
                    Stat::MagicalAttack => eq.weapon_m_atk = Some(val),
                    Stat::PhysicalAttackSpeed => eq.weapon_p_atk_spd = Some(val),
                    Stat::CriticalRate => eq.weapon_crit = Some(val),
                    _ => {}
                }
            }
            eq.weapon_atk_range = stats.atk_range;
            eq.weapon_random_dmg = stats.random_damage;
        }

        for item in inventory.equipped_items() {
            let Some(stats) = data.item_data.item_stats(item.item_id) else {
                continue;
            };
            for &(stat, val) in &stats.bonuses {
                match stat {
                    Stat::PhysicalDefence => eq.p_def += val,
                    Stat::MagicalDefence => eq.m_def += val,
                    Stat::AccuracyCombat => eq.accuracy += val,
                    Stat::AccuracyMagic => eq.magic_accuracy += val,
                    Stat::EvasionRate => eq.evasion += val,
                    Stat::MagicEvasionRate => eq.magic_evasion += val,
                    Stat::MagicCriticalRate => eq.m_crit += val,
                    // maxHp/maxMp item bonuses are added by
                    // `calc_max_hp`/`calc_max_mp`; adding them here counts them
                    // twice.
                    _ => {}
                }
            }
        }

        {
            use crate::model::enchant_bonus::{
                BODY_PART_ACCURACY_EVASION, BODY_PART_CRIT, BODY_PART_M_ATK, BODY_PART_P_ATK,
                BODY_PART_SPEED, BodyPartRate, body_part_enchant_bonus,
            };
            let bonus = |slot: PaperdollSlot, rate: BodyPartRate| {
                inventory
                    .paperdoll_item(slot)
                    .and_then(|it| {
                        data.item_data.get(it.item_id).map(|tpl| {
                            body_part_enchant_bonus(
                                tpl.crystal_type,
                                tpl.blessed,
                                it.enchant_level,
                                rate,
                            )
                        })
                    })
                    .unwrap_or(0.0)
            };
            eq.body_p_atk = 2.0 * bonus(PaperdollSlot::Chest, BODY_PART_P_ATK);
            eq.body_m_atk = 2.0 * bonus(PaperdollSlot::Chest, BODY_PART_M_ATK);
            eq.body_crit = bonus(PaperdollSlot::Legs, BODY_PART_CRIT);
            eq.body_accuracy = bonus(PaperdollSlot::Gloves, BODY_PART_ACCURACY_EVASION);
            eq.body_evasion = bonus(PaperdollSlot::Head, BODY_PART_ACCURACY_EVASION);
            eq.body_speed = bonus(PaperdollSlot::Feet, BODY_PART_SPEED);
        }
        eq
    }
}

impl Player {
    /// Re-derives from the class template, not from `self`, so it is
    /// idempotent: call after any level, buff or gear change. Weapon stats
    /// replace the class base; armor and jewel stats are summed on top.
    pub fn recalculate_stats(
        &self,
        data: &GameData,
        base: &BaseStats,
        mods: &StatModifiers,
        inventory: &Inventory,
        speeds: &mut Speeds,
        combat: &mut CombatStats,
    ) {
        let t = data
            .player_templates
            .get_or_base(self.class_id, self.base_class_id)
            .cloned()
            .unwrap_or_default();
        let tf_template = (self.transform_id != 0)
            .then(|| data.transforms.get(self.transform_id))
            .flatten()
            .map(|tf| tf.template(self.is_female));
        let mage_caster = crate::model::brooch_jewel::is_mage_caster(self.class_id, self.race);
        let eq = EquippedBonuses::from_inventory(inventory, data, &t, tf_template, mage_caster);
        let level_mod = data
            .transforms
            .level_mod(self.transform_id, self.is_female, self.level);
        let sb = &data.stat_bonus;
        let str_bonus = sb.bonus(BaseStat::Str, base.str_);
        let dex_bonus = sb.bonus(BaseStat::Dex, base.dex);
        let int_bonus = sb.bonus(BaseStat::Int, base.int_);
        let wit_bonus = sb.bonus(BaseStat::Wit, base.wit);
        let cha_bonus = sb.bonus(BaseStat::Cha, base.cha);
        // The client shows these truncated, not rounded, so nothing here
        // rounds.

        // A transform's `<base>` stands in for the weapon, except in `COMBAT`
        // and `MODE_CHANGE` forms, which keep the real weapon. `None` means the
        // weapon rules apply.
        let tf_base = (self.transform_id != 0)
            .then(|| data.transforms.get(self.transform_id))
            .flatten()
            .filter(|tf| !tf.kind.weapon_overrides_base())
            .and_then(|tf| tf.template(self.is_female).base.as_ref());
        // A value the transform does not set falls back to the class template,
        // never to the weapon; `<level>` rows do not override the form's
        // values.
        let tf_or = |tf: Option<f64>, weapon: Option<f64>, class_base: f64| {
            if tf_base.is_some() { tf } else { weapon }.unwrap_or(class_base)
        };

        let p_atk_base = tf_or(
            tf_base.and_then(|b| b.p_atk),
            eq.weapon_p_atk,
            f64::from(t.base_p_atk),
        );
        let m_atk_base = tf_or(
            tf_base.and_then(|b| b.m_atk),
            eq.weapon_m_atk,
            f64::from(t.base_m_atk),
        );
        let caps = &data.combat_caps;
        // A GM is held to every max cap too; only the run-speed cap is raised
        // for one.
        let cap = |max: f64| max;
        combat.p_atk = validate(
            mods,
            Stat::PhysicalAttack,
            finalize(
                mods,
                Stat::PhysicalAttack,
                (p_atk_base + eq.enchant_p_atk + eq.body_p_atk) * str_bonus * level_mod * cha_bonus,
            ),
            0.0,
            cap(caps.max_p_atk),
        );
        combat.m_atk = validate(
            mods,
            Stat::MagicalAttack,
            finalize(
                mods,
                Stat::MagicalAttack,
                (m_atk_base + eq.enchant_m_atk + eq.body_m_atk)
                    * (int_bonus * level_mod * cha_bonus).powf(2.2072),
            ),
            0.0,
            cap(caps.max_m_atk),
        );

        let p_def_pre = (f64::from(t.base_p_def) + eq.enchant_p_def + eq.p_def - eq.p_def_slot_sub)
            * cha_bonus
            * level_mod;
        combat.p_def = finalize_def(
            mods,
            Stat::PhysicalDefence,
            p_def_pre,
            f64::from(t.base_p_def) * 0.2,
        );
        let men_bonus = if base.men > 0 {
            sb.bonus(BaseStat::Men, base.men)
        } else {
            1.0
        };
        let m_def_pre = (f64::from(t.base_m_def) + eq.enchant_m_def + eq.m_def - eq.m_def_slot_sub)
            * cha_bonus
            * men_bonus
            * level_mod;
        combat.m_def = finalize_def(
            mods,
            Stat::MagicalDefence,
            m_def_pre,
            f64::from(t.base_m_def) * 0.2,
        );

        // No transform sets a magic attack speed, so `m_atk_spd` keeps the
        // class base under every form.
        let p_atk_spd_base = tf_or(
            tf_base.and_then(|b| b.attack_speed),
            eq.weapon_p_atk_spd,
            f64::from(t.base_p_atk_spd),
        );
        combat.p_atk_spd = validate(
            mods,
            Stat::PhysicalAttackSpeed,
            finalize_speed(
                mods,
                Stat::PhysicalAttackSpeed,
                p_atk_spd_base * dex_bonus * cha_bonus,
            ),
            1.0,
            cap(caps.max_p_atk_speed),
        )
        .to_i32();
        combat.m_atk_spd = validate(
            mods,
            Stat::MagicAttackSpeed,
            finalize_speed(
                mods,
                Stat::MagicAttackSpeed,
                f64::from(t.base_m_atk_spd) * wit_bonus * cha_bonus,
            ),
            1.0,
            cap(caps.max_m_atk_speed),
        )
        .to_i32();

        // Per mille. A weapon replaces only the physical base; magic crit adds
        // every piece's `mCritRate` to the class base.
        let crit_base = tf_or(
            tf_base.and_then(|b| b.crit_rate),
            eq.weapon_crit,
            f64::from(t.base_crit_rate),
        ) + eq.body_crit;
        let m_crit_base = f64::from(t.base_m_crit_rate) + eq.m_crit + eq.body_crit;
        combat.crit_hit = validate(
            mods,
            Stat::CriticalRate,
            finalize(mods, Stat::CriticalRate, crit_base * dex_bonus * 10.0),
            0.0,
            cap(caps.max_p_crit_rate),
        );
        combat.m_crit_hit = validate(
            mods,
            Stat::MagicCriticalRate,
            finalize(
                mods,
                Stat::MagicCriticalRate,
                m_crit_base * wit_bonus * 10.0,
            ),
            0.0,
            cap(caps.max_m_crit_rate) + finalize(mods, Stat::AddMaxMagicCriticalRate, 0.0),
        );
        let skill_crit_str_bonus = if base.str_ > 0 { str_bonus } else { 1.0 };
        combat.p_skill_crit_rate = validate(
            mods,
            Stat::CriticalRateSkill,
            finalize(
                mods,
                Stat::CriticalRateSkill,
                (f64::from(t.base_p_skill_crit_rate) + eq.body_crit) * skill_crit_str_bonus,
            ),
            0.0,
            cap(caps.max_p_skill_crit_rate),
        );

        let level = f64::from(self.level);
        let acc_ev_step = add_high_level_steps(0.0, self.level);
        combat.accuracy = finalize(
            mods,
            Stat::AccuracyCombat,
            f64::from(base.dex).sqrt() * 5.0 + level + acc_ev_step + eq.accuracy + eq.body_accuracy,
        )
        .to_i32();
        combat.magic_accuracy = finalize(
            mods,
            Stat::AccuracyMagic,
            f64::from(base.wit).sqrt() * 3.0 + level * 2.0 + eq.magic_accuracy + eq.body_accuracy,
        )
        .to_i32();
        // Evasion has a ceiling but no floor: debuffs may take it negative.
        combat.evasion = validate(
            mods,
            Stat::EvasionRate,
            finalize(
                mods,
                Stat::EvasionRate,
                f64::from(base.dex).sqrt() * 5.0
                    + level
                    + acc_ev_step
                    + eq.evasion
                    + eq.body_evasion,
            ),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        )
        .to_i32();
        combat.magic_evasion = validate(
            mods,
            Stat::MagicEvasionRate,
            finalize(
                mods,
                Stat::MagicEvasionRate,
                f64::from(base.wit).sqrt() * 3.0 + level * 2.0 + eq.magic_evasion + eq.body_evasion,
            ),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        )
        .to_i32();

        combat.atk_range = finalize(
            mods,
            Stat::PhysicalAttackRange,
            tf_or(
                tf_base.and_then(|b| b.attack_range),
                eq.weapon_atk_range.map(f64::from),
                f64::from(t.base_atk_range),
            ),
        )
        .to_i32();
        combat.random_dmg = tf_or(
            tf_base.and_then(|b| b.random_damage),
            eq.weapon_random_dmg.map(f64::from),
            10.0,
        )
        .to_i32();
        combat.shots_bonus_add = eq.shots_bonus - 1.0;

        self.recalculate_speeds(data, base, mods, &t, &eq, speeds);
    }

    /// Order: base speed (class, transform or mount), `RUN_SPD_BOOST`, swamp,
    /// R-grade boots, then buffs, so a swamp slows only the base. Mount speeds
    /// halve when the mount is 10+ levels above the rider.
    fn recalculate_speeds(
        &self,
        data: &GameData,
        base: &BaseStats,
        mods: &StatModifiers,
        t: &PlayerTemplate,
        eq: &EquippedBonuses,
        speeds: &mut Speeds,
    ) {
        let caps = &data.combat_caps;
        let ride = if self.is_mounted() {
            data.pet_data
                .get(self.mount_npc_id)
                .and_then(|pet| pet.level_row(self.mount_level))
        } else {
            None
        };
        let level_gap_penalty = if self.mount_level - self.level >= 10 {
            0.5
        } else {
            1.0
        };
        let moving = (self.transform_id != 0)
            .then(|| data.transforms.get(self.transform_id))
            .flatten()
            .filter(|tf| !tf.kind.is_stance())
            .map(|tf| tf.template(self.is_female));
        let swamp = speeds.swamp_multiplier;
        // `STAT_BONUS_SPEED`: the named base stat's value over 55 adds to every
        // base speed, after the boots bonus.
        let stat_bonus_speed = mods
            .add
            .get(&Stat::StatBonusSpeed)
            .and_then(|&ordinal| BaseStat::from_java_ordinal(i32::from(ordinal.to_i8())))
            .map_or(0.0, |stat| f64::from((base.get(stat) - 55).max(0)));
        let base_speed = |ride_spd: Option<f64>, class_base: f64| {
            (ride_spd.map_or(class_base, |s| s * level_gap_penalty) + caps.run_spd_boost) * swamp
                + eq.body_speed
                + stat_bonus_speed
        };
        speeds.run_spd = finalize(
            mods,
            Stat::RunSpeed,
            base_speed(
                ride.map(|r| r.ride_run_spd),
                moving
                    .and_then(|m| m.run_spd)
                    .unwrap_or(f64::from(t.base_run_spd)),
            ),
        );
        speeds.walk_spd = finalize(
            mods,
            Stat::WalkSpeed,
            base_speed(
                ride.map(|r| r.ride_walk_spd),
                moving
                    .and_then(|m| m.walk_spd)
                    .unwrap_or(f64::from(t.base_walk_spd)),
            ),
        );
        speeds.swim_run_spd = finalize(
            mods,
            Stat::SwimRunSpeed,
            base_speed(
                ride.map(|r| r.ride_fast_swim_spd),
                moving
                    .and_then(|m| m.swim_run_spd)
                    .unwrap_or(f64::from(t.base_swim_run_spd)),
            ),
        );
        speeds.swim_walk_spd = finalize(
            mods,
            Stat::SwimWalkSpeed,
            base_speed(
                ride.map(|r| r.ride_slow_swim_spd),
                moving
                    .and_then(|m| m.swim_walk_spd)
                    .unwrap_or(f64::from(t.base_swim_walk_spd)),
            ),
        );

        let speed_cap = if self.is_gm(data) {
            10_000.0
        } else {
            caps.max_run_speed
        };
        for (stat, spd) in [
            (Stat::RunSpeed, &mut speeds.run_spd),
            (Stat::WalkSpeed, &mut speeds.walk_spd),
            (Stat::SwimRunSpeed, &mut speeds.swim_run_spd),
            (Stat::SwimWalkSpeed, &mut speeds.swim_walk_spd),
        ] {
            *spd = validate(mods, stat, *spd, 1.0, speed_cap);
        }
    }
}
