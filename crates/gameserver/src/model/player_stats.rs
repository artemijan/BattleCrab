//! `Player::recalculate_stats` — the per-recalc pass that turns base stats,
//! equipment and active modifiers into the cached `CombatStats`/`Speeds` —
//! plus the equipment bonus table it reads.

use crate::data::GameData;
use crate::data::player_template::PlayerTemplate;

use super::Player;
use super::components::stats::{BaseStats, CombatStats, Speeds, StatModifiers};
use super::inventory::Inventory;
use super::stat_finalize::{finalize, finalize_def, finalize_speed};
use super::stats::{BaseStat, Stat};

/// Equipped-gear contributions to the combat finalizers, summarized from the
/// paperdoll once per recompute — Java re-reads item `getStats(...)` inside
/// each finalizer, but the numbers are the same. Two families, matching the
/// Java stat finalizers (see [`crate::data::item_data::template::ItemStats`]):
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
    /// `ShotsBonusFinalizer` — the weapon's enchant at its grade's rate.
    shots_bonus: f64,
    /// `getActiveWeaponInstance() != null` — gates the weapon-bonus P./M.Atk.
    has_weapon: bool,
    /// How many slots each defence finalizer's loop counts (the ones whose
    /// naked defence it subtracts): each adds a fifth of the armor bonus.
    p_def_slots: f64,
    m_def_slots: f64,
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
            has_weapon: false,
            p_def_slots: 0.0,
            m_def_slots: 0.0,
        }
    }
}

impl EquippedBonuses {
    fn from_inventory(inventory: &Inventory, data: &GameData, t: &PlayerTemplate) -> Self {
        use crate::model::inventory::PaperdollSlot;
        let mut eq = EquippedBonuses::default();

        // P/MDefenseFinalizer's slot loops: for every occupied armor slot,
        // subtract the class template's naked defense for that slot. The pDef
        // legs slot also counts when a full-armor chest covers the legs (its
        // `isPaperdollSlotEmpty(LEGS) || (CHEST is FULL_ARMOR)` guard).
        let occupied = |slot: PaperdollSlot| inventory.paperdoll_item(slot).is_some();
        let chest_is_full_armor = inventory
            .paperdoll_item(PaperdollSlot::Chest)
            .and_then(|it| data.item_data.get(it.item_id))
            .map(|tpl| tpl.body_part == crate::data::item_data::SLOT_FULL_ARMOR)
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
                eq.p_def_slot_sub += t.base_def_by_slot(slot as usize) as f64;
                eq.p_def_slots += 1.0;
            }
        }
        if occupied(PaperdollSlot::Legs) || chest_is_full_armor {
            eq.p_def_slot_sub += t.base_def_by_slot(PaperdollSlot::Legs as usize) as f64;
            eq.p_def_slots += 1.0;
        }
        for slot in [
            PaperdollSlot::LFinger,
            PaperdollSlot::RFinger,
            PaperdollSlot::LEar,
            PaperdollSlot::REar,
            PaperdollSlot::Neck,
        ] {
            if occupied(slot) {
                eq.m_def_slot_sub += t.base_def_by_slot(slot as usize) as f64;
                eq.m_def_slots += 1.0;
            }
        }

        // `ShotsBonusFinalizer`: `1 + enchantLevel·0.007`, read off the active
        // weapon instance. Java's `getActiveWeaponInstance()` is the right hand.
        if let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand) {
            eq.has_weapon = true;
            let crystal = data
                .item_data
                .get(weapon.item_id)
                .map(|t| t.crystal_type)
                .unwrap_or_default();
            eq.shots_bonus =
                crate::model::enchant_bonus::shots_bonus(crystal, weapon.enchant_level);
        }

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
                EnchantedPiece, enchant_bonus_applies, enchant_m_atk_bonus, enchant_m_def_bonus,
                enchant_p_atk_bonus, enchant_p_def_bonus,
            };
            let is_weapon = tpl.kind == crate::data::item_data::kinds::ItemKind::Weapon;
            let piece = EnchantedPiece {
                item_id: item.item_id,
                crystal: tpl.crystal_type,
                body_part,
                weapon_type: if is_weapon {
                    data.item_data.weapon_type(item.item_id)
                } else {
                    crate::data::item_data::kinds::WeaponType::None
                },
                immortality_weapon: is_weapon && tpl.immortality_weapon,
                enchant: item.enchant_level,
            };
            // `stat == PHYSICAL_ATTACK && equippedItem.isWeapon()` — the extra
            // weapon test Java applies only on this arm.
            if is_weapon && enchant_bonus_applies(body_part, declares(Stat::PhysicalAttack), false)
            {
                eq.enchant_p_atk += enchant_p_atk_bonus(&piece);
            }
            if enchant_bonus_applies(body_part, declares(Stat::MagicalAttack), false) {
                eq.enchant_m_atk += enchant_m_atk_bonus(&piece);
            }
            if enchant_bonus_applies(body_part, declares(Stat::PhysicalDefence), true) {
                eq.enchant_p_def += enchant_p_def_bonus(tpl.crystal_type, item.enchant_level);
            }
            if enchant_bonus_applies(body_part, declares(Stat::MagicalDefence), true) {
                eq.enchant_m_def += enchant_m_def_bonus(tpl.crystal_type, item.enchant_level);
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
    /// ways, matching the Java finalizers (see [`EquippedBonuses`]): the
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
        let eq = EquippedBonuses::from_inventory(inventory, data, &t);
        let level_mod = self.level_mod(data);
        let sb = &data.stat_bonus;
        let str_bonus = sb.bonus(BaseStat::Str, base.str_);
        let dex_bonus = sb.bonus(BaseStat::Dex, base.dex);
        let int_bonus = sb.bonus(BaseStat::Int, base.int_);
        let wit_bonus = sb.bonus(BaseStat::Wit, base.wit);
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
        // `getValue(stat, 0)` for a stat with no finalizer: its flat add.
        let value = |stat: Stat| finalize(mods, stat, 0.0);
        let mul = |stat: Stat| mods.mul.get(&stat).copied().unwrap_or(1.0);
        // With a weapon in hand, the `WEAPON_BONUS_*` add (`(int) getValue`)
        // and then its multiplier land on the weapon base.
        let weapon_bonus = |base: f64, add: Stat, multiplier: Stat| {
            if eq.has_weapon {
                (base + value(add).trunc()) * mul(multiplier)
            } else {
                base
            }
        };
        let p_atk_base = weapon_bonus(
            p_atk_base,
            Stat::WeaponBonusPhysicalAttack,
            Stat::WeaponBonusPhysicalAttackMultiplier,
        );
        let m_atk_base = weapon_bonus(
            m_atk_base,
            Stat::WeaponBonusMagicAttack,
            Stat::WeaponBonusMagicAttackMultiplier,
        );
        // Java adds `calcEnchantedItemBonus` to the weapon base *before* the
        // stat bonus and level mod, so an enchant on a level-80 character is
        // worth far more than the flat table suggests.
        combat.p_atk = (finalize(
            mods,
            Stat::PhysicalAttack,
            (p_atk_base + eq.enchant_p_atk + eq.body_p_atk) * str_bonus * level_mod,
        )
        .clamp(0.0, cap(caps.max_p_atk)))
        .trunc();
        // `(mul(MAGIC_ATTACK_BY_PHYSICAL_ATTACK) − 1) × getPAtk()` joins the
        // base before the M.Atk mul/add.
        let physical_bonus = (mul(Stat::MagicAttackByPhysicalAttack) - 1.0) * combat.p_atk.trunc();
        combat.m_atk = (finalize(
            mods,
            Stat::MagicalAttack,
            (m_atk_base + eq.enchant_m_atk + eq.body_m_atk) * (int_bonus * level_mod).powf(2.2072)
                + physical_bonus,
        )
        .clamp(0.0, cap(caps.max_m_atk)))
        .trunc();

        // P/MDefenseFinalizer: (naked base + summed gear def − the naked defense
        // of every occupied slot, plus a fifth of a positive armor bonus per
        // such slot) × levelMod (mDef also × MEN bonus), then the
        // `defaultValue` mul(≥0.5)/add and the `base × 0.2` floor.
        let armor_bonus = |stat: Stat, slots: f64| {
            let per_slot = value(stat) / 5.0;
            if per_slot > 0.0 {
                per_slot * slots
            } else {
                0.0
            }
        };
        let p_def_pre = (t.base_p_def as f64 + eq.enchant_p_def + eq.p_def - eq.p_def_slot_sub
            + armor_bonus(Stat::ArmorBonusPhysicalDefence, eq.p_def_slots))
            * level_mod;
        combat.p_def = (finalize_def(
            mods,
            Stat::PhysicalDefence,
            p_def_pre,
            t.base_p_def as f64 * 0.2,
        ))
        .trunc();
        let men_bonus = if base.men > 0 {
            sb.bonus(BaseStat::Men, base.men)
        } else {
            1.0
        };
        let m_def_pre = (t.base_m_def as f64 + eq.enchant_m_def + eq.m_def - eq.m_def_slot_sub
            + armor_bonus(Stat::ArmorBonusMagicalDefence, eq.m_def_slots))
            * men_bonus
            * level_mod;
        combat.m_def = (finalize_def(
            mods,
            Stat::MagicalDefence,
            m_def_pre,
            t.base_m_def as f64 * 0.2,
        ))
        .trunc();

        // P/MAttackSpeedFinalizer: weapon replaces base; `mul` floors at 0.7.
        // `<base attackSpeed=…>` feeds `Stat.PHYSICAL_ATTACK_SPEED` only —
        // no transform block sets a magic attack speed, so `m_atk_spd` below
        // keeps the class base under every form.
        let p_atk_spd_base = tf_or(
            tf_base.and_then(|b| b.attack_speed),
            eq.weapon_p_atk_spd,
            t.base_p_atk_spd as f64,
        );
        // A positive `STATIC_*_ATTACK_SPEED` is returned as is, uncapped.
        let static_or = |stat: Stat, finalized: f64| {
            let fixed = value(stat);
            if fixed > 0.0 { fixed } else { finalized }
        };
        combat.p_atk_spd = static_or(
            Stat::StaticPhysicalAttackSpeed,
            finalize_speed(mods, Stat::PhysicalAttackSpeed, p_atk_spd_base * dex_bonus)
                .clamp(1.0, cap(caps.max_p_atk_speed)),
        ) as i32;
        // `Formulas.calcAtkSpdMultiplier`: unrounded, uncapped, and with the raw
        // multiplier (no 0.7 floor).
        combat.atk_speed_mult_calc =
            dex_bonus * (p_atk_spd_base / 333.0) * mul(Stat::PhysicalAttackSpeed)
                + mods
                    .add
                    .get(&Stat::PhysicalAttackSpeed)
                    .copied()
                    .unwrap_or(0.0)
                    / 333.0;
        // `CreatureStat._attackSpeedMultiplier` starts at 1 and is only replaced
        // when the recalculation task runs (see `stat_pump::run`).
        if combat.atk_speed_mult == 0.0 {
            combat.atk_speed_mult = 1.0;
        }
        combat.m_atk_spd = static_or(
            Stat::StaticMagicalAttackSpeed,
            finalize_speed(
                mods,
                Stat::MagicAttackSpeed,
                t.base_m_atk_spd as f64 * wit_bonus,
            )
            .clamp(1.0, cap(caps.max_m_atk_speed)),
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
        // A playable's cap is `MaxPCritRate + getValue(ADD_MAX_PHYSICAL_CRITICAL_RATE, 0)`.
        combat.crit_hit = (finalize(mods, Stat::CriticalRate, crit_base * dex_bonus * 10.0).clamp(
            0.0,
            cap(caps.max_p_crit_rate) + value(Stat::AddMaxPhysicalCriticalRate),
        ))
        .trunc();
        // `(mul(MAGIC_CRITICAL_RATE_BY_CRITICAL_RATE) − 1) × getCriticalHit()`
        // joins the base before the mul/add.
        let crit_bonus =
            (mul(Stat::MagicCriticalRateByCriticalRate) - 1.0) * combat.crit_hit.trunc();
        combat.m_crit_hit = (finalize(
            mods,
            Stat::MagicCriticalRate,
            m_crit_base * wit_bonus * 10.0 + crit_bonus,
        )
        .clamp(
            0.0,
            cap(caps.max_m_crit_rate) + value(Stat::AddMaxMagicCriticalRate),
        ))
        .trunc();
        // `PSkillCritRateFinalizer`: `calcWeaponPlusBaseValue` (no item on this
        // dist declares `physicalSkillCriticalRate`, so the template's
        // `basePSkillCritRate` alone) plus the leggings bonus, × STR bonus × 10,
        // then the buff mul/add, clamped to `[0, MaxPSkillCritRate +
        // ADD_MAX_PHYSICAL_SKILL_CRITICAL_RATE]`.
        let skill_crit_str_bonus = if base.str_ > 0 { str_bonus } else { 1.0 };
        combat.p_skill_crit_rate = (finalize(
            mods,
            Stat::CriticalRateSkill,
            (f64::from(t.base_p_skill_crit_rate) + eq.body_crit) * skill_crit_str_bonus * 10.0,
        )
        .clamp(
            0.0,
            cap(caps.max_p_skill_crit_rate) + value(Stat::AddMaxPhysicalSkillCriticalRate),
        ))
        .trunc();

        // P/MAccuracyFinalizer, P/MEvasionRateFinalizer: `calcWeaponPlusBaseValue`
        // (no player template declares a base, so the summed gear) plus the
        // gloves (accuracy) or helm (evasion) enchant bonus. Essence drops the
        // DEX/WIT and level terms; accuracy comes from skills. `as i32`
        // truncates toward zero, matching Java's `(int)` display getter.
        combat.accuracy =
            finalize(mods, Stat::AccuracyCombat, eq.accuracy + eq.body_accuracy) as i32;
        combat.magic_accuracy = finalize(
            mods,
            Stat::AccuracyMagic,
            eq.magic_accuracy + eq.body_accuracy,
        ) as i32;
        // `PEvasionRateFinalizer` ends on `validateValue(…, Double.NEGATIVE_INFINITY,
        // MAX_EVASION)` — a **ceiling only**: evasion is allowed to go negative.
        combat.evasion = finalize(mods, Stat::EvasionRate, eq.evasion + eq.body_evasion)
            .min(cap(caps.max_evasion)) as i32;
        // `MEvasionRateFinalizer` runs the **same** `validateValue` ceiling as its
        // physical twin.
        combat.magic_evasion = finalize(
            mods,
            Stat::MagicEvasionRate,
            eq.magic_evasion + eq.body_evasion,
        )
        .min(cap(caps.max_evasion)) as i32;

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
        // `ShotsBonusFinalizer`: the weapon-enchant base plus the active
        // brooch jewel's bonus (the sapphire for a mage that is not an Orc,
        // the ruby for everyone else), then `Stat.defaultValue`'s mul/add
        // pair, which the `ShotsBonus` effects feed.
        let mage_caster = crate::model::class_names::is_mage(self.class_id)
            && crate::enums::Race::from_ordinal(self.race) != Some(crate::enums::Race::Orc);
        let jewel = if mage_caster {
            crate::model::brooch_jewel::active_sapphire(inventory)
        } else {
            crate::model::brooch_jewel::active_ruby(inventory)
        };
        let jewel_bonus = jewel.map_or(0.0, |j| j.bonus);
        combat.shots_bonus_add =
            finalize(mods, Stat::ShotsBonus, eq.shots_bonus + jewel_bonus) - 1.0;

        // SpeedFinalizer: every player speed stat gets `Config.RUN_SPD_BOOST`
        // added in `getBaseSpeed` (35 on this dist — see `CombatCaps`).
        // Buffs (Speed effect) apply through the add/mul maps like the combat
        // stats above; stored as f64 (Speeds is shared with NPCs, whose
        // templates don't take the player boost). The `as i16` in `user_info`
        // truncates for display, matching Java's `(int)` getter.
        // `SpeedFinalizer.getBaseSpeed`, in Java's order:
        //
        // 1. `calcWeaponPlusBaseValue` — the class template's speed, or a
        //    non-stance transform's `<moving>` value in its place;
        // 2. a mounted player's base speeds are the mount's `speed_on_ride` row
        //    (looked up at the *mount's* level), halved when the mount is 10+
        //    levels above the rider — the step-1 value only stands in when the
        //    species has no row (Java gets null back);
        // 3. `+ RUN_SPD_BOOST` for every player, a transformed one included;
        // 4. `× SwampZone.getMoveBonus()` inside a swamp.
        //
        // `calc` then adds the R-grade boots bonus, and only after all of that
        // do the buff mul/add apply — so a swamp slows the base, not the buffs.
        //
        // Java halves again on `player.isHungry()`, which is **inert** for a
        // rider — the predicate requires `hasPet()` and `mount()` unsummons the
        // pet a line after starting the feed, so it can never be true. See
        // `game_loop::admin::mounts::is_hungry`; omitted here deliberately
        // rather than "not ported".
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
        let base_speed = |ride_spd: Option<f64>, class_base: f64| {
            (ride_spd.map_or(class_base, |s| s * level_gap_penalty) + caps.run_spd_boost) * swamp
                + eq.body_speed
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

        // SpeedFinalizer's `validateValue`: players clamp to [1, MaxRunSpeed
        // + SPEED_LIMIT] (300 on this dist), a GM to [1, 10000].
        let speed_cap = if self.is_gm(data) {
            10_000.0
        } else {
            caps.max_run_speed + value(Stat::SpeedLimit)
        };
        // A positive `STATIC_SPEED` is every speed, returned before the cap.
        let static_speed = value(Stat::StaticSpeed);
        for spd in [
            &mut speeds.run_spd,
            &mut speeds.walk_spd,
            &mut speeds.swim_run_spd,
            &mut speeds.swim_walk_spd,
        ] {
            *spd = if static_speed > 0.0 {
                static_speed
            } else {
                spd.clamp(1.0, speed_cap)
            };
        }
    }
}
