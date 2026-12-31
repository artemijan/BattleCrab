//! `TriggerSkillBy*` — the chance-on-event effects.

use super::super::value_at;
use super::effect::Cx;
use super::id_list;
use crate::item_data::kinds::WeaponType;
use crate::model::skill;
use crate::model::skill::effects::AttackerType;
use crate::model::skill::target::TargetType;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;

    Some(match xml_name.as_str() {
        "TriggerSkillByDamageReceived" => {
            let Some(trigger) = damage_trigger(cx) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByDamageReceived {
                trigger,
                hp_percent: cx.int_param("hpPercent", 100),
            }]
        }
        // `params.getInt("skillId")` has no default: without it Java throws.
        "TriggerSkillByDeathBlow" if value_at(params, "skillId", level).is_some() => {
            let Some(trigger) = damage_trigger(cx) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByDeathBlow { trigger }]
        }
        "TriggerSkillByMagicType" => {
            let Some(target_type) = cx.target_type(TargetType::Target) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByMagicType {
                magic_types: id_list(params, "magicTypes", level),
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                // Java's default here is 0, which disables the
                // effect — unlike the damage twins' 1.
                skill_level: cx.int_param("skillLevel", 0),
                skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
                target_type,
                replace: value_at(params, "replace", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "TriggerSkillBySkill" => {
            let Some(target_type) = cx.target_type(TargetType::Target) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillBySkill {
                cast_skill_id: cx.int_param("castSkillId", 0),
                cast_skill_level: cx.int_param("castSkillLevel", 0),
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                skill_level: cx.int_param("skillLevel", 0),
                skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
                target_type,
                replace: value_at(params, "replace", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "TriggerSkillBySkillDamage" => {
            let Some(mut trigger) = damage_trigger(cx) else {
                return Some(Vec::new());
            };
            // This handler's `targetType` default is `TARGET`, and it reads
            // no `triggerSkills`.
            if value_at(params, "targetType", level).is_none() {
                trigger.target_type = TargetType::Target;
            }
            trigger.trigger_skills.clear();
            vec![skill::effects::SkillEffect::TriggerSkillBySkillDamage {
                attack_skill_id: cx.int_param("attackSkillId", 0),
                trigger,
            }]
        }
        "TriggerSkillByKill" => {
            let Some(victim_type) = instance_type(value_at(params, "victimType", level)) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByKill {
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                skill_level: cx.int_param("skillLevel", 0),
                victim_type,
            }]
        }
        "TriggerSkillByAvoid" => {
            let Some(target_type) = cx.target_type(TargetType::Target) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByAvoid {
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                skill_level: cx.int_param("skillLevel", 0),
                target_type,
                skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
            }]
        }
        "TriggerSkillByDamageDealt" => {
            let Some(trigger) = damage_trigger(cx) else {
                return Some(Vec::new());
            };
            // `"ALL"` (the default) is 0; otherwise `WeaponType.valueOf` per
            // `,`-separated name, OR'd into a mask.
            let allow_weapons = value_at(params, "allowWeapons", level)
                .filter(|v| !v.eq_ignore_ascii_case("ALL"))
                .map(|v| {
                    v.split(',')
                        .map(|w| {
                            w.trim()
                                .parse::<WeaponType>()
                                .unwrap_or_default()
                                .mask_bit()
                        })
                        .fold(0u32, |acc, b| acc | b)
                })
                .unwrap_or(0);
            let flag = |key: &str, default: bool| {
                value_at(params, key, level).map_or(default, |v| v.eq_ignore_ascii_case("true"))
            };
            vec![skill::effects::SkillEffect::TriggerSkillByDamageDealt {
                trigger,
                is_critical: flag("isCritical", false),
                allow_normal_attack: flag("allowNormalAttack", true),
                allow_skill_attack: flag("allowSkillAttack", false),
                allow_reflect: flag("allowReflect", false),
                allow_weapons,
            }]
        }
        _ => return None,
    })
}

/// `params.getEnum(key, InstanceType.class, InstanceType.Creature)`; `None`
/// for a name Java's `valueOf` would throw on.
fn instance_type(raw: Option<&str>) -> Option<AttackerType> {
    raw.map_or(Some(AttackerType::Creature), |name| name.parse().ok())
}

/// The constructor half both damage triggers share. `None` is Java's
/// `getEnum` throwing on an `attackerType` it does not know, which fails the
/// effect's construction; the dist names none.
fn damage_trigger(cx: &Cx<'_>) -> Option<skill::effects::DamageTrigger> {
    let text = |key: &str| value_at(cx.params, key, cx.level);
    let attacker_type = instance_type(text("attackerType"))?;
    let target_type = cx.target_type(TargetType::Self_)?;
    // `triggerSkills="id,level;id,level"` — Java `Integer.parseInt`s both
    // halves of every entry.
    let trigger_skills = text("triggerSkills")
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.split(';')
                .filter_map(|entry| {
                    let (id, lvl) = entry.split_once(',')?;
                    Some((id.trim().parse().ok()?, lvl.trim().parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(skill::effects::DamageTrigger {
        min_attacker_level: cx.int_param("minAttackerLevel", 1),
        max_attacker_level: cx.int_param("maxAttackerLevel", i32::MAX),
        min_damage: cx.int_param("minDamage", 1),
        chance: cx.int_param("chance", 100),
        skill_id: cx.int_param("skillId", 0),
        skill_level: cx.int_param("skillLevel", 1),
        target_type,
        attacker_type,
        skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
        trigger_skills,
    })
}
