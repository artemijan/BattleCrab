use commons::number::ToNumber;
use std::cell::RefCell;
use std::str::FromStr;

use super::super::registry::{EFFECT_REGISTRY, PERCENT_EFFECTS};
use super::super::{LeveledValues, ParsedEffect, SkillGaps, parsed_at, value_at};
use crate::model::skill;
use crate::model::skill::target::TargetType;
use crate::model::stats::{Stat, StatModifierType, StatQualifier};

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

    pub(super) fn int_param(&self, key: &str, default: i32) -> i32 {
        self.parsed(key).unwrap_or(default)
    }

    pub(super) fn parsed<T: FromStr>(&self, key: &str) -> Option<T> {
        parsed_at(self.params, key, self.level)
    }

    /// `None` for an unknown name, which drops the whole effect.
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

    /// Keeps the effect's armor and weapon conditions, but never the
    /// `<hpPercent>` gate.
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
        // A missing `<amount>` is a zero modifier, not a missing effect: the
        // buff still lands.
        Some(stat) => {
            let amount = param("amount").unwrap_or(0.0);
            let mut built = vec![stat_mod(stat, amount)];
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
        None => {
            SkillGaps::record(&mut gaps.borrow_mut().effects, xml_name, id);
            Vec::new()
        }
    }
}
