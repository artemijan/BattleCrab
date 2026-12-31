mod aggro;
mod control;
mod damage;
mod dispel;
pub(super) mod effect;
mod gathering;
mod stats;
mod summoning;
mod support;
mod ticks;
mod traits;
mod triggers;
mod utility;

use super::CondScope;
use super::EffectScope;
use super::GapMap;
use super::LeveledValues;
use super::ParsedCondition;
use super::ParsedEffect;
use super::SkillGaps;
use super::conditions::build_condition;
use super::parsed_at;
use super::record_unported_condition;
use super::value_at;
use crate::model::skill;
use crate::model::skill::target::{AffectObject, AffectScope, TargetType};
use commons::number::ToNumber;
use commons::util::parse_list;

use std::cell::RefCell;
use std::str::FromStr;

pub(crate) fn build_skill(
    id: i32,
    name: &str,
    level: i32,
    sub: i32,
    values: &LeveledValues,
    effects: &[ParsedEffect],
    conditions: &[ParsedCondition],
    gaps: &RefCell<SkillGaps>,
) -> skill::Skill {
    {
        // Integers are read through f64 and truncated: an enchant expression
        // can give a fraction.
        let get_i = |field: &str, default: i32| {
            value_at(values, field, level)
                .and_then(|v| {
                    v.parse::<i32>()
                        .ok()
                        .or_else(|| v.parse::<f64>().ok().map(commons::number::ToNumber::to_i32))
                })
                .unwrap_or(default)
        };
        let get_f = |field: &str, default: f64| {
            value_at(values, field, level)
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let self_continuous = value_at(values, "operateType", level) == Some("A3");
        let operate_type = operate_type_of(values, level, id, gaps);
        let synergy = value_at(values, "operateType", level) == Some("A6");
        let not_broadcastable = matches!(
            value_at(values, "operateType", level),
            Some("AU" | "A5" | "A6" | "TG" | "T")
        );
        let fly = match value_at(values, "operateType", level) {
            Some("DA1" | "DA2") => Some(skill::target::SkillFly::ToTarget),
            Some("DA3") => Some(skill::target::SkillFly::Back),
            Some("DA4") => Some(skill::target::SkillFly::TargetLeft),
            Some("DA5") => Some(skill::target::SkillFly::TargetRight),
            _ => None,
        };
        // `OperateType` folds A1 and A2 together, so continuity is read from
        // the raw string.
        let is_continuous = matches!(
            value_at(values, "operateType", level),
            Some("A2" | "A3" | "A4" | "A5" | "A6" | "DA2" | "DA4" | "DA5")
        );
        let target_type = parse_or_gap(
            value_at(values, "targetType", level),
            (TargetType::Self_, TargetType::Other),
            &mut gaps.borrow_mut().target_types,
            id,
        );
        let abnormal_visuals: Vec<i16> = value_at(values, "abnormalVisualEffect", level)
            .unwrap_or("")
            .split(';')
            .filter_map(|n| skill::abnormal::abnormal_visual_client_id(n.trim()))
            .collect();
        // `overHit` is an effect param: any damage effect declaring it arms the
        // whole skill, except `MagicalSoulDamage`, which never reads it.
        let over_hit = effects
            .iter()
            .filter(|e| e.applies_at(level, sub) && e.name != "MagicalSoulDamage")
            .any(|e| {
                value_at(&e.params, "overHit", level)
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
            });
        let toggle_group_id = get_i("toggleGroupId", 0);
        let trait_type =
            value_at(values, "trait", level).map_or_default(skill::traits::TraitType::from_xml);
        let affect_scope = parse_or_gap(
            value_at(values, "affectScope", level),
            (AffectScope::Single, AffectScope::Other),
            &mut gaps.borrow_mut().affect_scopes,
            id,
        );
        let affect_object = parse_or_gap(
            value_at(values, "affectObject", level),
            (AffectObject::All, AffectObject::Other),
            &mut gaps.borrow_mut().affect_objects,
            id,
        );
        let affect_range = get_i("affectRange", 0);
        // (min, max); a bare value sets only min.
        let affect_limit = value_at(values, "affectLimit", level).map_or((0, 0), |v| {
            let mut parts = v.split('-').map(|p| p.trim().parse::<i32>().unwrap_or(0));
            (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
        });
        // `unused;startDegree;radius;angle`.
        let fan_range = value_at(values, "fanRange", level).map_or([0; 4], |v| {
            let mut out = [0i32; 4];
            for (slot, part) in out.iter_mut().zip(v.split(';')) {
                *slot = part.trim().parse().unwrap_or(0);
            }
            out
        });

        let cond_scope = |want: CondScope| -> Vec<skill::condition::SkillCondition> {
            conditions
                .iter()
                .filter(|c| c.scope == want)
                .filter_map(|c| {
                    let built = build_condition(c, level, sub);
                    if built.is_none() {
                        record_unported_condition(&mut gaps.borrow_mut(), c, id);
                    }
                    built
                })
                .collect()
        };
        let build_scope = |want: EffectScope| {
            effects
                .iter()
                .filter(|e| e.applies_at(level, sub) && e.scope == want)
                .flat_map(|e| effect::of(e, level, id, gaps))
                .collect::<Vec<_>>()
        };
        let skill_effects = build_scope(EffectScope::General);
        // Every effect name at this level, ported or not.
        let effect_names: Vec<String> = effects
            .iter()
            .filter(|e| e.applies_at(level, sub) && e.scope == EffectScope::General)
            .map(|e| e.name.clone())
            .collect();
        let self_effects = build_scope(EffectScope::SelfScope);
        let pve_effects = build_scope(EffectScope::Pve);
        let player_effects = build_scope(EffectScope::Pvp);
        let channeling_effects = build_scope(EffectScope::Channeling);
        // The `START` and `END` scopes run instant effects only; a continuous
        // one is never started.
        let start_effects = build_scope(EffectScope::Start);
        let end_effects: Vec<_> = build_scope(EffectScope::End)
            .into_iter()
            .filter(|e| !matches!(e, skill::effects::SkillEffect::TrackLimitedSkill))
            .collect();

        skill::Skill {
            id,
            level,
            sub_level: sub,
            name: name.to_string(),
            display_id: None,
            icon: value_at(values, "icon", level)
                .unwrap_or("icon.skill0000")
                .to_string(),
            operate_type,
            is_continuous,
            target_type,
            over_hit,
            soul_max_consume_count: get_i("soulMaxConsumeCount", 0),
            charge_consume_count: get_i("chargeConsume", 0),
            abnormal_visuals,
            toggle_group_id,
            affect_scope,
            trait_type,
            affect_object,
            affect_range,
            affect_limit,
            fan_range,
            magic_type: get_i("isMagic", 0),
            static_reuse: value_at(values, "staticReuse", level) == Some("true"),
            magic_level: get_i("magicLevel", 0),
            activate_rate: get_i("activateRate", -1),
            lvl_bonus_rate: get_i("lvlBonusRate", 0),
            magic_critical_rate: get_f("magicCriticalRate", 0.0),
            effect_point: get_i("effectPoint", 0),
            blocked_in_olympiad: value_at(values, "blockedInOlympiad", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            cast_range: get_i("castRange", -1),
            effect_range: get_i("effectRange", -1),
            hit_time: get_i("hitTime", 0),
            next_action: parsed_at(values, "nextAction", level).unwrap_or_default(),
            abnormal_resists: semicolon_list(values, "abnormalResists", level),
            hit_cancel_time: get_f("hitCancelTime", 0.0),
            cool_time: get_i("coolTime", 0),
            reuse_delay: get_i("reuseDelay", 0),
            reuse_delay_group: get_i("reuseDelayGroup", -1),
            mp_consume: get_i("mpConsume", 0),
            mp_initial_consume: get_i("mpInitialConsume", 0),
            hp_consume: get_i("hpConsume", 0),
            without_action: value_at(values, "withoutAction", level) == Some("true"),
            is_suicide_attack: value_at(values, "isSuicideAttack", level) == Some("true"),
            is_mentoring: value_at(values, "isMentoring", level) == Some("true"),
            is_recovery_herb: value_at(values, "isRecoveryHerb", level) == Some("true"),
            item_consume_id: get_i("itemConsumeId", 0),
            item_consume_count: get_i("itemConsumeCount", 0),
            abnormal_time: get_i("abnormalTime", 0),
            abnormal_level: get_i("abnormalLevel", 0),
            abnormal_type: value_at(values, "abnormalType", level)
                .unwrap_or("NONE")
                .to_string(),
            can_be_dispelled: value_at(values, "canBeDispelled", level).is_none_or(|v| v == "true"),
            is_debuff: value_at(values, "isDebuff", level) == Some("true"),
            is_triggered_skill: value_at(values, "isTriggeredSkill", level) == Some("true"),
            excluded_from_check: value_at(values, "excludedFromCheck", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            shared_with_summon: value_at(values, "isSharedWithSummon", level)
                .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            // The datapack writes both `true` and `True`, so compare ignoring
            // case.
            delete_abnormal_on_leave: value_at(values, "deleteAbnormalOnLeave", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            stay_after_death: ["stayAfterDeath", "irreplaceableBuff", "isNecessaryToggle"]
                .iter()
                .any(|tag| {
                    value_at(values, tag, level).is_some_and(|v| v.eq_ignore_ascii_case("true"))
                }),
            can_cast_while_disabled: value_at(values, "canCastWhileDisabled", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            removed_on_damage: value_at(values, "removedOnDamage", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            removed_on_any_action_except_move: value_at(
                values,
                "removedOnAnyActionExceptMove",
                level,
            )
            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            abnormal_instant: value_at(values, "abnormalInstant", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            irreplaceable_buff: value_at(values, "irreplaceableBuff", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            subordination_abnormal_type: value_at(values, "subordinationAbnormalType", level)
                .unwrap_or("NONE")
                .to_string(),
            fame_point_consume: get_i("famePointConsume", 0),
            clan_rep_consume: get_i("clanRepConsume", 0),
            block_action_use_skill: value_at(values, "blockActionUseSkill", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            display_in_list: value_at(values, "displayInList", level)
                .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            hiding_messages: value_at(values, "isHidingMessages", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                || matches!(
                    value_at(values, "operateType", level),
                    Some("P" | "A5" | "A6" | "TG")
                ),
            operate_code: value_at(values, "operateType", level)
                .unwrap_or_default()
                .to_string(),
            effects: skill_effects,
            effect_names,
            self_continuous,
            synergy,
            not_broadcastable,
            necessary_toggle: value_at(values, "isNecessaryToggle", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            attach_toggle_group_id: get_i("attachToggleGroupId", -1),
            attach_skills: value_at(values, "attachSkillList", level)
                .unwrap_or("")
                .split(';')
                .filter_map(|pair| {
                    let (required, skill) = pair.split_once(',')?;
                    Some((required.trim().parse().ok()?, skill.trim().parse().ok()?))
                })
                .collect(),
            fly,
            self_effects,
            pve_effects,
            pvp_effects: player_effects,
            channeling_effects,
            start_effects,
            end_effects,
            basic_property: parsed_at(values, "basicProperty", level).unwrap_or_default(),
            conditions: cond_scope(CondScope::General),
            target_conditions: cond_scope(CondScope::Target),
            passive_conditions: cond_scope(CondScope::Passive),
            mp_per_channeling: get_i("mpPerChanneling", get_i("mpConsume", 0)),
            channeling_skill_id: get_i("channelingSkillId", 0),
            channeling_tick_ms: (get_f("channelingTickInterval", 0.0) * 1000.0).to_i32(),
            channeling_start_ms: (get_f("channelingStart", 0.0) * 1000.0).to_i32(),
            attribute_type: parsed_at(values, "attributeType", level),
            attribute_value: get_i("attributeValue", 0),
        }
    }
}

fn operate_type_of(
    values: &LeveledValues,
    level: i32,
    id: i32,
    gaps: &RefCell<SkillGaps>,
) -> skill::target::OperateType {
    match value_at(values, "operateType", level) {
        // An unmapped operate type reads as `Other`, and such a skill cannot be
        // cast at all.
        Some("A1" | "A2" | "A3" | "A4" | "A5" | "A6" | "DA1" | "DA2" | "DA3" | "DA4" | "DA5") => {
            skill::target::OperateType::Active
        }
        Some("P") => skill::target::OperateType::Passive,
        Some("T" | "TG" | "AU") => skill::target::OperateType::Toggle,
        Some("CA1" | "CA2" | "CA5") => skill::target::OperateType::Channeling,
        other => {
            if let Some(raw) = other {
                SkillGaps::record(&mut gaps.borrow_mut().operate_types, raw, id);
            }
            skill::target::OperateType::Other
        }
    }
}

/// Absent reads as `absent`; an unmapped name is recorded as a gap and reads as
/// `other`.
fn parse_or_gap<T: FromStr>(
    raw: Option<&str>,
    (absent, other): (T, T),
    unported: &mut GapMap,
    id: i32,
) -> T {
    let Some(raw) = raw else { return absent };
    raw.parse().unwrap_or_else(|_| {
        SkillGaps::record(unported, raw, id);
        other
    })
}

pub(super) fn semicolon_list(values: &LeveledValues, key: &str, level: i32) -> Vec<String> {
    value_at(values, key, level).map_or_default(|v| {
        v.split(';')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

pub(super) fn id_list(values: &LeveledValues, key: &str, level: i32) -> Vec<i32> {
    parse_list(value_at(values, key, level).unwrap_or_default(), ';')
}

pub(super) fn instance_id_set(params: &LeveledValues, level: i32) -> Vec<i32> {
    let mut instance_ids = id_list(params, "instanceId", level);
    instance_ids.sort_unstable();
    instance_ids.dedup();
    instance_ids
}
