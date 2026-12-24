//! Turning accumulated `StatModifiers` into a final stat value — Java's
//! `Stat.getValue` and the finalizers that deviate from it.

use crate::data::GameData;

use crate::game_loop;

use super::Player;
use super::components;
use super::components::stats::{BaseStats, StatModifiers};
use super::inventory::Inventory;
use super::skill::effects::StatModifierEffect;
use super::stats::{Stat, StatModifierType};

/// `Stat.defaultValue`: `base * mul + add` from the accumulated modifier
/// maps (1.0/0.0 when nothing has touched this stat). `pub(crate)`: also used
/// by `game_loop::combat::shield_stats`, which finalizes `ShieldDefence`/
/// `ShieldDefenceRate` over the equipped shield's own `sDef`/`rShld` outside
/// the `recalculate_stats` pass (shield block stats aren't cached on
/// `CombatStats`, so they're finalized fresh at combat-lookup time instead).
///
/// **This is the one place the order lives.** Java's `getValue(stat, base)` is
/// `(mul × base) + add`, and the alternative reading — folding `add` inside the
/// multiply — agrees on every stat carrying only one kind of modifier, so a
/// respelling of this formula elsewhere can be wrong for years without a test
/// noticing. `water::breath_ms` was, until 2026-08-18. Call this; do not
/// rewrite it.
///
/// **One term is deliberately missing.** Java adds
/// `getMoveTypeValue(stat, creature.getMoveType())`, which this cannot: the
/// move type is not a property of `StatModifiers`. That is safe only because
/// of what the datapack contains — the sole stats any `StatByMoveType` effect
/// on this dist targets are `REGENERATE_*` (64 entries) and `EVASION` (1), and
/// both are finalized at their own call sites, which do add the term
/// (`game_loop::stats::regen`, `game_loop::combat`). A stat that acquires a
/// `by_move_type` entry **and** comes through here would silently lose it, so
/// check that before routing a new stat to this function.
pub(crate) fn finalize(mods: &StatModifiers, stat: Stat, base: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    let mul = mods.mul.get(&stat).copied().unwrap_or(1.0);
    let add = mods.add.get(&stat).copied().unwrap_or(0.0);
    base * mul + add
}

/// A finalizer's `validateValue(value, min, max)` behind Java's
/// `CreatureStat.getValue` fixed-value short-circuit: a fixed value
/// (`//setparam`, `//gmspeed`) never reaches the finalizer, so it comes back
/// as set, unclamped.
pub(crate) fn validate(mods: &StatModifiers, stat: Stat, value: f64, min: f64, max: f64) -> f64 {
    if mods.fixed.contains_key(&stat) {
        value
    } else {
        value.clamp(min, max)
    }
}

/// `P/MDefenseFinalizer.defaultValue`: `mul` floors at 0.5, and the result is
/// floored at `base × 0.2` (the class template's naked defense × 0.2) so a
/// heavy defense debuff can't drop below a fifth of the naked value.
pub(super) fn finalize_def(mods: &StatModifiers, stat: Stat, base: f64, floor: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    let mul = mods.mul.get(&stat).copied().unwrap_or(1.0).max(0.5);
    let add = mods.add.get(&stat).copied().unwrap_or(0.0);
    (base * mul + add).max(floor)
}

/// `P/MAttackSpeedFinalizer.defaultValue`: same shape, but `mul` floors at
/// 0.7 instead of applying whatever's in the map directly (so an absent or
/// tiny buff doesn't produce a slower-than-0.7x cast/attack speed).
pub(super) fn finalize_speed(mods: &StatModifiers, stat: Stat, base: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    let mul = mods.mul.get(&stat).copied().unwrap_or(1.0).max(0.7);
    let add = mods.add.get(&stat).copied().unwrap_or(0.0);
    base * mul + add
}

/// The armor-conditioned passive buffs currently in effect for a player: for
/// every known passive skill carrying stat effects, the subset whose
/// `<armorType>` condition passes against the worn gear, as a hidden permanent
/// `ActiveBuff` (Java's `Player.addSkill` passive effects, re-evaluated at pump
/// time). Skills whose effects are all gated out contribute nothing. Shared by
/// `from_char` (enter-world) and `game_loop::stats::passive_skills` (equip changes).
/// `BaseStats` = the class template's eight values **plus every flat bonus that
/// stacks onto them**: worn hennas (Java `recalcHennaStats`) and complete armor
/// sets (`BaseStatFinalizer`'s `getBaseStatValue`).
///
/// This exists because the composition had drifted into three hand-rolled
/// copies — the login build, the henna redraw, and (once sets landed) the
/// paperdoll change — and a term added to one is invisible to the others. Any
/// new flat base-stat source belongs here and nowhere else.
///
/// `None` when the object has no `Player`, i.e. nothing to compose for.
pub(crate) fn compose_base_stats(world: &crate::world::World, oid: i32) -> Option<BaseStats> {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.class_id, p.base_class_id))?;
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default();
    let hs = world.data.hennas.stat_sums(&slots);
    let sets = game_loop::items::armor_sets::set_stat_sums(world, oid);
    let mut base = compose_base_stats_from(&t, &hs, &sets);
    if let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) {
        base.refinalize(mods);
    }
    Some(base)
}

/// [`compose_base_stats`]'s arithmetic, for the login path that has the three
/// inputs in hand before the object exists to look them up on.
///
/// Java sums the set bonus as a double into the finalizer's base value and the
/// consumer truncates; every `<stat val>` on this dist is a whole number, so
/// the cast is exact rather than lossy.
pub(crate) fn compose_base_stats_from(
    t: &crate::data::player_template::PlayerTemplate,
    hs: &crate::data::henna_data::HennaStatSums,
    sets: &crate::data::armor_set_data::ArmorSetStats,
) -> BaseStats {
    BaseStats::composed([
        t.base_str + hs.str_ + sets.str_ as i32,
        t.base_dex + hs.dex + sets.dex as i32,
        t.base_con + hs.con + sets.con as i32,
        t.base_int + hs.int_ + sets.int_ as i32,
        t.base_wit + hs.wit + sets.wit as i32,
        t.base_men + hs.men + sets.men as i32,
        t.base_luc + hs.luc + sets.luc as i32,
        t.base_cha + hs.cha + sets.cha as i32,
    ])
}

/// Java `CreatureStat.mergeAdd`/`mergeMul`/`mergeMoveTypeValue`/
/// `mergePositionTypeValue` — accumulate one effect's contribution into the
/// modifier maps (multiple buffs on the same stat stack).
///
/// A *qualified* effect goes to its own map instead of `add`/`mul`, exactly as
/// Java routes it: it must not be folded into `add`/`mul`, or it would apply in
/// every state rather than the one it names. Each kind keeps Java's own merge
/// and identity — move type adds into 0.0, position multiplies into 1.0 — so
/// `mode` is not consulted on either path.
pub(crate) fn apply_modifier(mods: &mut StatModifiers, effect: &StatModifierEffect) {
    use crate::model::stats::StatQualifier;
    match effect.qualifier {
        Some(StatQualifier::MoveType(move_type)) => {
            *mods
                .by_move_type
                .entry((effect.stat, move_type))
                .or_insert(0.0) += effect.amount;
            return;
        }
        Some(StatQualifier::Position(position)) => {
            // `mergePositionTypeValue(stat, position, (amount/100)+1, MathUtil::mul)`
            // — the percentage is turned into a multiplier by the *handler*,
            // not the merge, and stacking positions multiply.
            *mods
                .by_position
                .entry((effect.stat, position))
                .or_insert(1.0) *= (effect.amount / 100.0) + 1.0;
            return;
        }
        Some(StatQualifier::StrongestAttackAttribute(element)) => {
            // `getAttackElementValue` is `(int) getValue(*_POWER)`; the first
            // strictly greater positive value wins, FIRE when none is positive.
            let best = crate::model::attributes::strongest_attack(|el| {
                crate::model::attributes::element_value(mods, el, false, 0.0)
            })
            .unwrap_or(crate::model::stats::Element::Fire);
            if best != element {
                return;
            }
        }
        None => {}
    }
    match effect.mode {
        StatModifierType::Diff => {
            *mods.add.entry(effect.stat).or_insert(0.0) += effect.amount;
        }
        // `Stat.CRITICAL_RATE` is the one stat whose *mul* function is
        // `MathUtil::add` (`Stat.java:133`), and its only percent source,
        // the `CriticalRate` handler, merges `amount / 100` rather than
        // `amount / 100 + 1`: the percents sum onto the reset 1, so +30 % and
        // +20 % make 1.5, not 1.56.
        StatModifierType::Per if effect.stat == crate::model::stats::Stat::CriticalRate => {
            *mods.mul.entry(effect.stat).or_insert(1.0) += effect.amount / 100.0;
        }
        StatModifierType::Per => {
            let entry = mods.mul.entry(effect.stat).or_insert(1.0);
            *entry *= (effect.amount / 100.0) + 1.0;
        }
    }
}

/// Java `Stat.weaponBaseValue` → `IStatFunction.calcWeaponBaseValue`: for a
/// player, the **right-hand weapon's** own declaration of a stat *replaces* the
/// class-template base (a two-handed weapon lives in RHand too). `None`
/// bare-handed, or when the weapon declares nothing for that stat, which is
/// the caller's cue to keep the template value.
///
/// The stat recompute inlines this rule for the five weapon-replace stats it
/// finalizes; this is the same read for callers outside that pass —
/// `calcAtkSpdMultiplier` needs the attack-speed one to scale a physical
/// skill's cast time, and used to take the class base instead.
pub(crate) fn weapon_base_stat(inventory: &Inventory, data: &GameData, stat: Stat) -> Option<f64> {
    let weapon = inventory.paperdoll_item(crate::model::inventory::PaperdollSlot::RHand)?;
    let stats = data.item_data.item_stats(weapon.item_id)?;
    stats
        .bonuses
        .iter()
        .find(|&&(s, _)| s == stat)
        .map(|&(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn per(stat: Stat, amount: f64) -> StatModifierEffect {
        StatModifierEffect {
            stat,
            mode: StatModifierType::Per,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        }
    }

    /// Round 8: `CRITICAL_RATE`'s mul merges with `MathUtil::add` and the
    /// `CriticalRate` handler merges `amount / 100`, so +30 % and +20 % on a
    /// base of 100 give `100 × (1 + 0.3 + 0.2)` = 150 — while every other
    /// percent stat still compounds: P.Atk 100 × 1.3 × 1.2 = 156.
    #[test]
    fn critical_rate_percents_sum_and_others_compound() {
        let mut mods = StatModifiers::default();
        for amount in [30.0, 20.0] {
            apply_modifier(&mut mods, &per(Stat::CriticalRate, amount));
            apply_modifier(&mut mods, &per(Stat::PhysicalAttack, amount));
        }
        assert!((finalize(&mods, Stat::CriticalRate, 100.0) - 150.0).abs() < 1e-9);
        assert!((finalize(&mods, Stat::PhysicalAttack, 100.0) - 156.0).abs() < 1e-9);
        // A crit debuff subtracts the same way: 1 + 0.3 + 0.2 − 0.6 = 0.9.
        apply_modifier(&mut mods, &per(Stat::CriticalRate, -60.0));
        assert!((finalize(&mods, Stat::CriticalRate, 100.0) - 90.0).abs() < 1e-9);
    }
}
