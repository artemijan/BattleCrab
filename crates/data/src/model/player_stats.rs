//! `Player::recalculate_stats` — the per-recalc pass that turns base stats,
//! equipment and active modifiers into the cached `CombatStats`/`Speeds` —
//! plus the equipment bonus table it reads.

use crate::GameData;
use crate::player_template::PlayerTemplate;

use super::Player;
use super::components::stats::{BaseStats, CombatStats, Speeds, StatModifiers};
use super::inventory::Inventory;
use super::stat_finalize::{finalize, finalize_def, finalize_speed, validate};
use super::stats::{BaseStat, Stat};

/// Equipped-gear contributions to the combat finalizers, summarized from the
/// paperdoll once per recompute — Java re-reads item `getStats(...)` inside
/// each finalizer, but the numbers are the same. Two families, matching the
/// Java stat finalizers (see [`crate::item_data::template::ItemStats`]):
///   * **weapon-replace** bases (`None` ⇒ fall back to the class template
///     base) — `calcWeaponBaseValue`, the equipped weapon only;
///   * **sum-add** contributions (0.0 when nothing equipped adds them) —
///     summed across every equipped piece.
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
    /// `mCritRate` summed over every piece — `MCritRateFinalizer` reads
    /// `calcWeaponPlusBaseValue`, so R-grade leggings add theirs to the class
    /// base rather than a weapon replacing it.
    m_crit: f64,
    /// `calcEnchantBodyPart` per finalizer — see
    /// [`crate::model::enchant_bonus::body_part_enchant_bonus`]. `body_p_atk`
    /// and `body_m_atk` count the chest **twice**: Java asks for `CHEST` and
    /// `FULL_ARMOR`, and both resolve to the chest slot.
    body_p_atk: f64,
    body_m_atk: f64,
    body_crit: f64,
    body_accuracy: f64,
    body_evasion: f64,
    body_speed: f64,
    /// Sum of `getBaseDefBySlot` over the *occupied* pDef/mDef slots — the naked
    /// slot defenses the P/MDefenseFinalizer subtracts so worn gear replaces
    /// (not stacks on) the class base. See the finalizer loops in Java's
    /// `PDefenseFinalizer`/`MDefenseFinalizer`.
    p_def_slot_sub: f64,
    m_def_slot_sub: f64,
    /// `calcEnchantedItemBonus` per stat — the extra attack/defence an
    /// **enchanted** piece contributes on top of its own declared value. Java
    /// folds each into its finalizer *before* the stat bonus and level mod, so
    /// they are carried separately rather than merged into `p_def`/`weapon_p_atk`.
    enchant_p_atk: f64,
    enchant_m_atk: f64,
    enchant_p_def: f64,
    enchant_m_def: f64,
    /// `ShotsBonusFinalizer` — `1 + enchantLevel·0.007` off the equipped weapon.
    shots_bonus: f64,
}

/// Hand-written rather than derived: `shots_bonus`'s identity is **1**, and a
/// derived `0.0` would silently delete every soulshot's damage bonus.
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

        // P/MDefenseFinalizer's slot loops: for every occupied armor slot,
        // subtract the class template's naked defense for that slot. The pDef
        // legs slot also counts when a full-armor chest covers the legs (its
        // `isPaperdollSlotEmpty(LEGS) || (CHEST is FULL_ARMOR)` guard).
        let occupied = |slot: PaperdollSlot| inventory.paperdoll_item(slot).is_some();
        // `transform.getBaseDefBySlot(player, slot)` while transformed: the
        // form's `<defense>`/`<magicDefense>` value, else the class's.
        let slot_def = |slot: PaperdollSlot| {
            tf.and_then(|tt| tt.base_def_by_slot.get(&(slot as usize)).copied())
                .unwrap_or_else(|| t.base_def_by_slot(slot as usize)) as f64
        };
        let chest_is_full_armor = inventory
            .paperdoll_item(PaperdollSlot::Chest)
            .and_then(|it| data.item_data.get(it.item_id))
            .map(|tpl| tpl.body_part == crate::item_data::SLOT_FULL_ARMOR)
            .unwrap_or(false);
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

        // `ShotsBonusFinalizer`: `1 + enchantLevel·0.007`, read off the active
        // weapon instance. Java's `getActiveWeaponInstance()` is the right hand.
        if let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand) {
            eq.shots_bonus = crate::model::enchant_bonus::shots_bonus(weapon.enchant_level);
        }
        // …plus the brooch jewel's: a mage caster's sapphire, anyone else's ruby.
        let jewel = if mage_caster {
            crate::model::brooch_jewel::active_sapphire(inventory)
        } else {
            crate::model::brooch_jewel::active_ruby(inventory)
        };
        eq.shots_bonus += jewel.map_or(0.0, |j| j.bonus);

        // `calcEnchantedItemBonus`, run once over the paperdoll instead of once
        // per finalizer: Java calls it from `PAttackFinalizer`,
        // `MAttackFinalizer`, `PDefenseFinalizer` and `MDefenseFinalizer`, each
        // asking about its own stat, and the per-item gate differs by stat only
        // through `enchant_bonus_applies`.
        for item in inventory
            .equipped_items()
            .into_iter()
            .filter(|i| i.enchant_level > 0)
        {
            let Some(tpl) = data.item_data.get(item.item_id) else {
                continue;
            };
            let declares = |stat: Stat| {
                data.item_data
                    .item_stats(item.item_id)
                    .is_some_and(|st| st.bonuses.iter().any(|&(s, v)| s == stat && v > 0.0))
            };
            let body_part = tpl.body_part;
            use crate::model::enchant_bonus::{
                enchant_bonus_applies, enchant_def_bonus, enchant_m_atk_bonus, enchant_p_atk_bonus,
            };
            // `stat == PHYSICAL_ATTACK && equippedItem.isWeapon()` — the extra
            // weapon test Java applies only on this arm.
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

        // Weapon-replace stats come from the right-hand slot only (Java
        // `calcWeaponBaseValue`); a two-handed weapon also lives in RHand.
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

        // Sum-add stats are summed across every equipped piece (Java's
        // finalizer paperdoll loop / `calcWeaponPlusBaseValue`). `accCombat`
        // lives on weapons too, so this deliberately includes the weapon.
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
                    // maxHp/maxMp item bonuses are folded in by
                    // `calc_max_hp`/`calc_max_mp` themselves
                    // (`equipped_stat_sum`) — adding them here would count
                    // them twice.
                    _ => {}
                }
            }
        }

        // `calcEnchantBodyPart`: one slot per finalizer, R grade at +4 and up.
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
    /// Java `CreatureStat.recalculateStats` narrowed to the combat stats G6
    /// computes. Re-derives from the class template's base values (not from
    /// `self`, so it's idempotent) × `BaseStat` bonus × level mod, folds in the
    /// equipped gear's `<stats>` contributions, then `stats_add`/`stats_mul`
    /// (buffs). Call after any level/buff/gear change. Gear applies in two
    /// ways, matching the Java finalizers (see `EquippedBonuses`): the
    /// weapon's pAtk/mAtk/atk-speed/crit *replace* the naked class base before
    /// the STR/level multipliers; armor/jewel pDef/mDef/accuracy/evasion are
    /// *summed* on top. maxHp/maxMp gear bonuses are **not** missing: they are
    /// computed on a separate path, `calc_max_hp`/`calc_max_mp`, which folds the
    /// same `equipped_stat_sum` for `Stat::MaxHp`/`MaxMp`.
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
        // Salvation's `chaBonus`, a player-only factor in the P/M attack,
        // P/M defence and both attack-speed finalizers.
        let cha_bonus = sb.bonus(BaseStat::Cha, base.cha);
        // Java's stat display getters (`getPAtk`/`getPDef`/…) return `(int)
        // getValue()` — a truncation toward zero, *not* a round. The engine
        // stores the finalized double and the packet layer truncates (`as i32`
        // in `user_info`), so nothing here rounds; the `as i32`/`.trunc()`
        // casts below match Java's display exactly.

        // Java `IStatFunction.calcWeaponBaseValue`: a transform's `<base>` block
        // stands in for the equipped weapon — but only for the forms the weapon
        // branch *excludes*. That `else if` fires when the player is
        // untransformed **or** the form is `COMBAT`/`MODE_CHANGE`, and it
        // overwrites whatever the transform contributed; so a COMBAT form keeps
        // swinging its real weapon, and every other form (NON_COMBAT,
        // RIDING_MODE, PURE_STAT, FLYING, CURSED) fights with the template's
        // numbers instead. `None` here means "weapon rules apply as usual".
        //
        // Live on both transforms a player can actually enter on this dist —
        // 105 (NON_COMBAT) and 20008 (RIDING_MODE); see the reachability census
        // in `data::transform_data`.
        let tf_base = (self.transform_id != 0)
            .then(|| data.transforms.get(self.transform_id))
            .flatten()
            .filter(|tf| !tf.kind.weapon_overrides_base())
            .and_then(|tf| tf.template(self.is_female).base.as_ref());
        // Each field falls back to the *class* template value, never to the
        // weapon's: Java's `getStats(stat, baseTemplateValue)` hands back the
        // template default for any key the transform doesn't set.
        //
        // J, fixed: Java's `Transform.getStats` then overwrites the form's
        // value with `data.getStats(stat, defaultValue)` whenever the
        // player's level has a `<level>` row (levels 1–99 on most forms), and
        // those rows carry only hp/mp/cp and regen — so the class base comes
        // back for every stat here. The port keeps the form's value, as the
        // NPC path does (`npc_transformed_template`).
        let tf_or = |tf: Option<f64>, weapon: Option<f64>, class_base: f64| {
            if tf_base.is_some() { tf } else { weapon }.unwrap_or(class_base)
        };

        // PAttackFinalizer / MAttackFinalizer: the equipped weapon's pAtk/mAtk
        // replaces the naked base (`calcWeaponBaseValue`) before STR/level.
        let p_atk_base = tf_or(
            tf_base.and_then(|b| b.p_atk),
            eq.weapon_p_atk,
            t.base_p_atk as f64,
        );
        let m_atk_base = tf_or(
            tf_base.and_then(|b| b.m_atk),
            eq.weapon_m_atk,
            t.base_m_atk as f64,
        );
        let caps = &data.combat_caps;
        // Every max cap below goes through Java's `validateValue`, which holds
        // a GM to it like anyone else (the `!creature.isGM()` exemption is
        // commented out); only the run-speed cap is raised for a GM.
        let cap = |max: f64| max;
        // Java adds `calcEnchantedItemBonus` to the weapon base *before* the
        // stat bonus and level mod, so an enchant on a level-80 character is
        // worth far more than the flat table suggests.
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

        // P/MDefenseFinalizer: (naked base + summed gear def − the naked defense
        // of every occupied slot) × CHA bonus × levelMod (mDef also × MEN
        // bonus), then the `defaultValue` mul(≥0.5)/add and the `base × 0.2`
        // floor.
        let p_def_pre = (t.base_p_def as f64 + eq.enchant_p_def + eq.p_def - eq.p_def_slot_sub)
            * cha_bonus
            * level_mod;
        combat.p_def = finalize_def(
            mods,
            Stat::PhysicalDefence,
            p_def_pre,
            t.base_p_def as f64 * 0.2,
        );
        let men_bonus = if base.men > 0 {
            sb.bonus(BaseStat::Men, base.men)
        } else {
            1.0
        };
        let m_def_pre = (t.base_m_def as f64 + eq.enchant_m_def + eq.m_def - eq.m_def_slot_sub)
            * cha_bonus
            * men_bonus
            * level_mod;
        combat.m_def = finalize_def(
            mods,
            Stat::MagicalDefence,
            m_def_pre,
            t.base_m_def as f64 * 0.2,
        );

        // P/MAttackSpeedFinalizer: weapon replaces base; `mul` floors at 0.7.
        // `<base attackSpeed=…>` feeds `Stat.PHYSICAL_ATTACK_SPEED` only —
        // no transform block sets a magic attack speed, so `m_atk_spd` below
        // keeps the class base under every form.
        let p_atk_spd_base = tf_or(
            tf_base.and_then(|b| b.attack_speed),
            eq.weapon_p_atk_spd,
            t.base_p_atk_spd as f64,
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
        ) as i32;
        combat.m_atk_spd = validate(
            mods,
            Stat::MagicAttackSpeed,
            finalize_speed(
                mods,
                Stat::MagicAttackSpeed,
                t.base_m_atk_spd as f64 * wit_bonus * cha_bonus,
            ),
            1.0,
            cap(caps.max_m_atk_speed),
        ) as i32;

        // P/MCritRateFinalizer (in per-mille, ×10). Only the *physical* rate
        // goes through `calcWeaponBaseValue` (the weapon replaces the base, and
        // an armour piece's `critRate` is never read); `MCritRateFinalizer` uses
        // `calcWeaponPlusBaseValue`, the class base plus every piece's
        // `mCritRate`, which a transform's `<base>` never sets. Both add the
        // R-grade leggings bonus.
        let crit_base = tf_or(
            tf_base.and_then(|b| b.crit_rate),
            eq.weapon_crit,
            t.base_crit_rate as f64,
        ) + eq.body_crit;
        let m_crit_base = t.base_m_crit_rate as f64 + eq.m_crit + eq.body_crit;
        combat.crit_hit = validate(
            mods,
            Stat::CriticalRate,
            finalize(mods, Stat::CriticalRate, crit_base * dex_bonus * 10.0),
            0.0,
            cap(caps.max_p_crit_rate),
        );
        // A playable's cap is `MaxMCritRate + getValue(ADD_MAX_MAGIC_CRITICAL_RATE, 0)`.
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
        // `PSkillCritRateFinalizer`: `calcWeaponPlusBaseValue` (no item on this
        // dist declares `physicalSkillCriticalRate`, so the template's
        // `basePSkillCritRate` alone) plus the leggings bonus, × STR bonus, then
        // the buff mul/add, clamped to `[0, MaxPSkillCritRate]`.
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

        // P/MAccuracyFinalizer, P/MEvasionRateFinalizer. Gear accuracy/evasion
        // sums add on top (`calcWeaponPlusBaseValue`). `as i32` truncates toward
        // zero, matching Java's `(int)` display getter. The high-level +N steps
        // above level 69 apply only to the *physical* P{Accuracy,EvasionRate}
        // finalizers for players (the M-variants for players have no steps).
        let level = self.level as f64;
        // High-level bonus steps from P{Accuracy,EvasionRate}Finalizer: at lv 80
        // this sums to +12 (11 for >69, +1 for >77).
        let hi_level_step = |lvl: i32| -> f64 {
            let mut b = 0.0;
            if lvl > 69 {
                b += (lvl - 69) as f64;
            }
            if lvl > 77 {
                b += 1.0;
            }
            if lvl > 80 {
                b += 2.0;
            }
            if lvl > 87 {
                b += 2.0;
            }
            if lvl > 92 {
                b += 1.0;
            }
            if lvl > 97 {
                b += 1.0;
            }
            b
        };
        let acc_ev_step = hi_level_step(self.level);
        combat.accuracy = finalize(
            mods,
            Stat::AccuracyCombat,
            (base.dex as f64).sqrt() * 5.0 + level + acc_ev_step + eq.accuracy + eq.body_accuracy,
        ) as i32;
        combat.magic_accuracy = finalize(
            mods,
            Stat::AccuracyMagic,
            (base.wit as f64).sqrt() * 3.0 + level * 2.0 + eq.magic_accuracy + eq.body_accuracy,
        ) as i32;
        // `PEvasionRateFinalizer` ends on `validateValue(…, Double.NEGATIVE_INFINITY,
        // MAX_EVASION)` — a **ceiling only**. Evasion is allowed to go negative,
        // and 309 skills on this dist carry a `PhysicalEvasion` effect reaching
        // −60, which is more than a low-level character's whole base; flooring
        // it at 0 would hand them evasion they should not have.
        combat.evasion = validate(
            mods,
            Stat::EvasionRate,
            finalize(
                mods,
                Stat::EvasionRate,
                (base.dex as f64).sqrt() * 5.0 + level + acc_ev_step + eq.evasion + eq.body_evasion,
            ),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        ) as i32;
        // `MEvasionRateFinalizer` runs the **same** `validateValue` ceiling as its
        // physical twin — `MAX_EVASION` (250 here), which a level-80 caster's
        // `sqrt(WIT)·3 + level·2` base can pass once buffs pile on.
        combat.magic_evasion = validate(
            mods,
            Stat::MagicEvasionRate,
            finalize(
                mods,
                Stat::MagicEvasionRate,
                (base.wit as f64).sqrt() * 3.0 + level * 2.0 + eq.magic_evasion + eq.body_evasion,
            ),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        ) as i32;

        // Weapon range / damage spread replace the class template constants
        // while a weapon is equipped (`PRangeFinalizer` / `RandomDamageFinalizer`).
        // `PRangeFinalizer` is a plain `defaultValue(base*mul+add)` finalizer —
        // Archery 431/Long Shot 113/Rapid Fire 413/Snipe 972 (`PhysicalAttackRange`,
        // all `<weaponType>BOW</weaponType>`-conditioned) previously had no stat
        // to land on here at all.
        combat.atk_range = finalize(
            mods,
            Stat::PhysicalAttackRange,
            tf_or(
                tf_base.and_then(|b| b.attack_range),
                eq.weapon_atk_range.map(|r| r as f64),
                t.base_atk_range as f64,
            ),
        ) as i32;
        // `RandomDamageFinalizer` is `calcWeaponBaseValue` too, so a
        // transform's `randomDamage` replaces the weapon's spread the same way.
        // The bare `10` is the class-template stand-in Java reads from the
        // player template's own RANDOM_DAMAGE default.
        combat.random_dmg = tf_or(
            tf_base.and_then(|b| b.random_damage),
            eq.weapon_random_dmg.map(|d| d as f64),
            10.0,
        ) as i32;
        // `ShotsBonusFinalizer`. Nothing on this dist declares a `shotBonus`
        // stat modifier, so `Stat.defaultValue`'s mul/add pair is the identity
        // and the weapon enchant and the brooch jewel are the whole of it.
        combat.shots_bonus_add = eq.shots_bonus - 1.0;

        self.recalculate_speeds(data, base, mods, &t, &eq, speeds);
    }

    /// The speed half of [`Self::recalculate_stats`].
    ///
    /// SpeedFinalizer: every player speed stat gets `Config.RUN_SPD_BOOST`
    /// added in `getBaseSpeed` (35 on this dist — see `CombatCaps`).
    /// Buffs (Speed effect) apply through the add/mul maps like the combat
    /// stats above; stored as f64 (Speeds is shared with NPCs, whose
    /// templates don't take the player boost). The `as i16` in `user_info`
    /// truncates for display, matching Java's `(int)` getter.
    /// `SpeedFinalizer.getBaseSpeed`, in Java's order:
    ///
    /// 1. `calcWeaponPlusBaseValue` — the class template's speed, or a
    ///    non-stance transform's `<moving>` value in its place;
    /// 2. a mounted player's base speeds are the mount's `speed_on_ride` row
    ///    (looked up at the *mount's* level), halved when the mount is 10+
    ///    levels above the rider — the step-1 value only stands in when the
    ///    species has no row (Java gets null back);
    /// 3. `+ RUN_SPD_BOOST` for every player, a transformed one included;
    /// 4. `× SwampZone.getMoveBonus()` inside a swamp.
    ///
    /// `calc` then adds the R-grade boots bonus, and only after all of that
    /// do the buff mul/add apply — so a swamp slows the base, not the buffs.
    ///
    /// Java halves again on `player.isHungry()`, which is **inert** for a
    /// rider — the predicate requires `hasPet()` and `mount()` unsummons the
    /// pet a line after starting the feed, so it can never be true. See
    /// `game_loop::admin::mounts::is_hungry`; omitted here deliberately
    /// rather than "not ported".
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
        // The form's `<moving>` speeds (`calcWeaponPlusBaseValue` →
        // `Transform.getStats`). J, fixed: the same level-row shadowing as
        // the `<base>` values above would put the class speeds back; the
        // form's speeds are kept.
        let moving = (self.transform_id != 0)
            .then(|| data.transforms.get(self.transform_id))
            .flatten()
            .filter(|tf| !tf.kind.is_stance())
            .map(|tf| tf.template(self.is_female));
        let swamp = speeds.swamp_multiplier;
        // `SpeedFinalizer`'s `STAT_BONUS_SPEED` term (Superior Light Armor
        // Mastery): `getAdd(STAT_BONUS_SPEED, -1)` names a `BaseStat`, and its
        // value over 55 adds to every base speed after the boots bonus.
        let stat_bonus_speed = mods
            .add
            .get(&Stat::StatBonusSpeed)
            .and_then(|&ordinal| {
                crate::model::stats::BaseStat::from_java_ordinal(ordinal as i8 as i32)
            })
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
                    .unwrap_or(t.base_run_spd as f64),
            ),
        );
        speeds.walk_spd = finalize(
            mods,
            Stat::WalkSpeed,
            base_speed(
                ride.map(|r| r.ride_walk_spd),
                moving
                    .and_then(|m| m.walk_spd)
                    .unwrap_or(t.base_walk_spd as f64),
            ),
        );
        speeds.swim_run_spd = finalize(
            mods,
            Stat::SwimRunSpeed,
            base_speed(
                ride.map(|r| r.ride_fast_swim_spd),
                moving
                    .and_then(|m| m.swim_run_spd)
                    .unwrap_or(t.base_swim_run_spd as f64),
            ),
        );
        speeds.swim_walk_spd = finalize(
            mods,
            Stat::SwimWalkSpeed,
            base_speed(
                ride.map(|r| r.ride_slow_swim_spd),
                moving
                    .and_then(|m| m.swim_walk_spd)
                    .unwrap_or(t.base_swim_walk_spd as f64),
            ),
        );

        // SpeedFinalizer's `validateValue`: players clamp to [1, MaxRunSpeed]
        // (300 on this dist), a GM to [1, 10000].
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
