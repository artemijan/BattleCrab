//! Turning one parsed `<effect>` into the `SkillEffect`s it produces.
//!
//! The name match is split across the family modules below, each returning
//! `None` for a name it does not own, so an effect falls through to the
//! `EFFECT_REGISTRY` stat lookup and then to the gap record — the same order
//! the single match had.

use commons::number::ToNumber;
use std::cell::RefCell;
use std::str::FromStr;

use super::super::registry::{EFFECT_REGISTRY, PERCENT_EFFECTS};
use super::super::{LeveledValues, ParsedEffect, SkillGaps, parsed_at, value_at};
use crate::model::skill;
use crate::model::skill::target::TargetType;
use crate::model::stats::{Stat, StatModifierType, StatQualifier};

/// Everything an effect arm reads: the effect's own `<params>` plus the two
/// values derived from them before the match (`modifier_mode`, `hp_percent`).
pub(super) struct Cx<'a> {
    pub xml_name: &'a String,
    pub params: &'a LeveledValues,
    pub mode: &'a String,
    pub groups: &'a Vec<skill::effects::RestorationGroup>,
    pub armor_condition: &'a u8,
    pub weapon_condition: &'a u32,
    pub level: i32,
    pub modifier_mode: StatModifierType,
    pub hp_percent: i32,
}

impl Cx<'_> {
    pub(super) fn param(&self, key: &str) -> Option<f64> {
        self.parsed(key)
    }

    /// An integer `<key>`, or `default` when absent or unparseable.
    pub(super) fn int_param(&self, key: &str, default: i32) -> i32 {
        self.parsed(key).unwrap_or(default)
    }

    /// `<key>` as a number or as an enum's datapack name.
    pub(super) fn parsed<T: FromStr>(&self, key: &str) -> Option<T> {
        parsed_at(self.params, key, self.level)
    }

    /// The `<targetType>`, `default` when absent. `None` for a name Java's
    /// `getEnum` would throw on, which fails the whole effect.
    pub(super) fn target_type(&self, default: TargetType) -> Option<TargetType> {
        match value_at(self.params, "targetType", self.level) {
            None => Some(default),
            Some(raw) => raw.parse().ok(),
        }
    }

    pub(super) fn stat_mod(&self, stat: Stat, amount: f64) -> skill::effects::SkillEffect {
        skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
            stat,
            mode: self.modifier_mode,
            amount,
            armor_condition: *self.armor_condition,
            weapon_condition: *self.weapon_condition,
            qualifier: None,
            two_handed: false,
            hp_percent: self.hp_percent,
        })
    }

    /// A modifier whose mode the handler fixes instead of reading `<mode>` —
    /// Java's `AbstractStatPercentEffect` family and the move-type/position
    /// stats. Keeps the effect's armor/weapon conditions, but never the
    /// `<hpPercent>` gate [`Self::stat_mod`] carries.
    pub(super) fn fixed_stat_mod(
        &self,
        stat: Stat,
        mode: StatModifierType,
        amount: f64,
        qualifier: Option<StatQualifier>,
    ) -> skill::effects::SkillEffect {
        skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
            stat,
            mode,
            amount,
            armor_condition: *self.armor_condition,
            weapon_condition: *self.weapon_condition,
            qualifier,
            ..Default::default()
        })
    }

    /// Java's two-stat `AbstractStatEffect(params, mulStat, addStat)`: the
    /// `<amount>` pumps `per` in `PER` mode and `diff` otherwise.
    pub(super) fn stat_mod_by_mode(
        &self,
        per: Stat,
        diff: Stat,
    ) -> Vec<skill::effects::SkillEffect> {
        let stat = if self.modifier_mode == StatModifierType::Per {
            per
        } else {
            diff
        };
        self.param("amount")
            .map(|amount| self.stat_mod(stat, amount))
            .into_iter()
            .collect()
    }
}

/// One `<effect>` → the effects it contributes at `level`.
pub(in crate::skill_data) fn of(
    e: &ParsedEffect,
    level: i32,
    id: i32,
    gaps: &RefCell<SkillGaps>,
) -> Vec<skill::effects::SkillEffect> {
    let (xml_name, params, mode, groups, armor_condition, weapon_condition) = (
        &e.name,
        &e.params,
        &e.mode,
        &e.groups,
        &e.armor_condition,
        &e.weapon_condition,
    );
    let modifier_mode = if mode == "PER" {
        StatModifierType::Per
    } else {
        StatModifierType::Diff
    };
    // `AbstractConditionalHpEffect`'s `<hpPercent>`: the five handlers that
    // extend it (`PhysicalAttack`, `PhysicalDefence`, `PhysicalEvasion`,
    // `CriticalRate`, `HpRegen`) are otherwise ordinary stat effects, and every one of them reaches this
    // function through `EFFECT_REGISTRY` — so reading the parameter here covers
    // the family without a per-name arm. Absent → 0 → unconditional, which is
    // Java's `_hpPercent <= 0` case.
    let cx = Cx {
        xml_name,
        params,
        mode,
        groups,
        armor_condition,
        weapon_condition,
        level,
        modifier_mode,
        hp_percent: 0,
    };
    let hp_percent = cx.param("hpPercent").unwrap_or(0.0).to_i32();
    let cx = Cx { hp_percent, ..cx };
    let param = |key: &str| cx.param(key);
    let stat_mod = |stat: Stat, amount: f64| cx.stat_mod(stat, amount);

    if let Some(v) = super::aggro::build(&cx) {
        return v;
    }
    if let Some(v) = super::control::build(&cx) {
        return v;
    }
    if let Some(v) = super::damage::build(&cx) {
        return v;
    }
    if let Some(v) = super::dispel::build(&cx) {
        return v;
    }
    if let Some(v) = super::gathering::build(&cx) {
        return v;
    }
    if let Some(v) = super::stats::build(&cx) {
        return v;
    }
    if let Some(v) = super::summoning::build(&cx) {
        return v;
    }
    if let Some(v) = super::support::build(&cx) {
        return v;
    }
    if let Some(v) = super::ticks::build(&cx) {
        return v;
    }
    if let Some(v) = super::traits::build(&cx) {
        return v;
    }
    if let Some(v) = super::triggers::build(&cx) {
        return v;
    }
    if let Some(v) = super::utility::build(&cx) {
        return v;
    }

    match EFFECT_REGISTRY
        .iter()
        .find(|(n, _)| n == xml_name)
        .map(|(_, s)| *s)
    {
        Some(stat) if PERCENT_EFFECTS.iter().any(|n| n == xml_name) => vec![cx.fixed_stat_mod(
            stat,
            StatModifierType::Per,
            param("amount").unwrap_or(1.0),
            None,
        )],
        // `AbstractStatEffect`/`AbstractStatAddEffect` read
        // `params.getDouble("amount", 0)`: an effect with no `<amount>` (Single
        // Note 19442 writes bare `<value>` rows) is a zero pump, not a missing
        // effect — the buff still lands.
        Some(stat) => {
            let amount = param("amount").unwrap_or(0.0);
            let mut built = vec![stat_mod(stat, amount)];
            // `MaxHp`/`MaxMp`/`MaxCp`: `params.getBoolean("heal", false)`.
            if matches!(stat, Stat::MaxHp | Stat::MaxMp | Stat::MaxCp)
                && value_at(params, "heal", level).is_some_and(|v| v.eq_ignore_ascii_case("true"))
            {
                built.push(skill::effects::SkillEffect::MaxVitalHeal {
                    stat,
                    per: modifier_mode == StatModifierType::Per,
                    amount,
                });
            }
            built
        }
        // Nothing recognised this name: the effect is
        // dropped and, if it was the skill's only one, so
        // is the whole buff. Recorded, not silent.
        None => {
            SkillGaps::record(&mut gaps.borrow_mut().effects, xml_name, id);
            Vec::new()
        }
    }
}
