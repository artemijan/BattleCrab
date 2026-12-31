use crate::GameData;
use commons::number::ToNumber;

use super::components::stats::{BaseStats, StatModifiers};
use super::inventory::Inventory;
use super::skill::effects::StatModifierEffect;
use super::stats::{Stat, StatModifierType};

/// `base * mul + add`, in that order: call this instead of rewriting it. It
/// lacks the move-type term, so a stat with a `by_move_type` entry must not
/// come through here.
#[must_use]
pub fn finalize(mods: &StatModifiers, stat: Stat, base: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    base * mods.mul_of(stat) + mods.add_of(stat)
}

/// A fixed value (`//setparam`, `//gmspeed`) is returned as set, unclamped.
pub(crate) fn validate(mods: &StatModifiers, stat: Stat, value: f64, min: f64, max: f64) -> f64 {
    if mods.fixed.contains_key(&stat) {
        value
    } else {
        value.clamp(min, max)
    }
}

pub(super) fn add_high_level_steps(base: f64, level: i32) -> f64 {
    let mut value = base;
    if level > 69 {
        value += f64::from(level - 69);
    }
    for (above, step) in [(77, 1.0), (80, 2.0), (87, 2.0), (92, 1.0), (97, 1.0)] {
        if level > above {
            value += step;
        }
    }
    value
}

pub(super) fn finalize_def(mods: &StatModifiers, stat: Stat, base: f64, floor: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    let value = base * mods.mul_of(stat).max(0.5) + mods.add_of(stat);
    value.max(floor)
}

pub(super) fn finalize_speed(mods: &StatModifiers, stat: Stat, base: f64) -> f64 {
    if let Some(&fixed) = mods.fixed.get(&stat) {
        return fixed;
    }
    base * mods.mul_of(stat).max(0.7) + mods.add_of(stat)
}

/// Must stay the same sum as `compose_base_stats`.
#[must_use]
pub fn compose_base_stats_from(
    t: &crate::player_template::PlayerTemplate,
    hs: &crate::henna_data::HennaStats,
    sets: &crate::armor_set_data::ArmorSetStats,
) -> BaseStats {
    BaseStats::composed([
        t.base_str + hs.str_ + sets.str_.to_i32(),
        t.base_dex + hs.dex + sets.dex.to_i32(),
        t.base_con + hs.con + sets.con.to_i32(),
        t.base_int + hs.int_ + sets.int_.to_i32(),
        t.base_wit + hs.wit + sets.wit.to_i32(),
        t.base_men + hs.men + sets.men.to_i32(),
        t.base_luc + hs.luc + sets.luc.to_i32(),
        t.base_cha + hs.cha + sets.cha.to_i32(),
    ])
}

/// A qualified effect goes to its own map, never `add`/`mul`, or it would apply
/// in every state.
pub fn apply_modifier(mods: &mut StatModifiers, effect: &StatModifierEffect) {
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
            *mods
                .by_position
                .entry((effect.stat, position))
                .or_insert(1.0) *= (effect.amount / 100.0) + 1.0;
            return;
        }
        Some(StatQualifier::StrongestAttackAttribute(element)) => {
            // The first strictly greater positive value wins; FIRE when none is
            // positive.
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
        // `CriticalRate` percents are summed, not compounded: +30% and +20%
        // make x1.5.
        StatModifierType::Per if effect.stat == Stat::CriticalRate => {
            *mods.mul.entry(effect.stat).or_insert(1.0) += effect.amount / 100.0;
        }
        StatModifierType::Per => {
            let entry = mods.mul.entry(effect.stat).or_insert(1.0);
            *entry *= (effect.amount / 100.0) + 1.0;
        }
    }
}

/// The right-hand weapon's value replaces the class base; `None` bare-handed or
/// undeclared, then keep the template value.
#[must_use]
pub fn weapon_base_stat(inventory: &Inventory, data: &GameData, stat: Stat) -> Option<f64> {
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

    #[test]
    fn critical_rate_percents_sum_and_others_compound() {
        let mut mods = StatModifiers::default();
        for amount in [30.0, 20.0] {
            apply_modifier(&mut mods, &per(Stat::CriticalRate, amount));
            apply_modifier(&mut mods, &per(Stat::PhysicalAttack, amount));
        }
        assert!((finalize(&mods, Stat::CriticalRate, 100.0) - 150.0).abs() < 1e-9);
        assert!((finalize(&mods, Stat::PhysicalAttack, 100.0) - 156.0).abs() < 1e-9);
        apply_modifier(&mut mods, &per(Stat::CriticalRate, -60.0));
        assert!((finalize(&mods, Stat::CriticalRate, 100.0) - 90.0).abs() < 1e-9);
    }
}
