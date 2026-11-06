//! `TriggerSkillBy*` — the chance-on-event effects.

use super::super::value_at;
use super::effect::Cx;
use crate::model::skill;
use crate::model::stats::Stat;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        mode,
        groups,
        armor_condition,
        weapon_condition,
        values,
        level,
        modifier_mode,
        hp_percent,
    } = cx;
    let _ = (
        mode,
        groups,
        armor_condition,
        weapon_condition,
        values,
        modifier_mode,
        hp_percent,
    );
    let _stat_mod = |stat: Stat, amount: f64| cx.stat_mod(stat, amount);

    Some(match xml_name.as_str() {
        // `attackSkillId` is mandatory.
        "CallSkillOnEnemyDeath" => {
            match super::super::value_at(cx.params, "attackSkillId", cx.level)
                .and_then(|v| v.parse::<i32>().ok())
            {
                Some(attack_id) => vec![skill::effects::SkillEffect::CallSkillOnEnemyDeath {
                    chance: cx.int_param("chance", 100),
                    skill: (cx.int_param("skillId", 0), cx.int_param("skillLevel", 0)),
                    attack_skill: (attack_id, cx.int_param("attackSkillLevel", 1)),
                }],
                None => Vec::new(),
            }
        }
        "TriggerSkillByDamageReceived" => {
            let Some(trigger) = damage_trigger(cx) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByDamageReceived {
                trigger,
                hp_percent: cx.int_param("hpPercent", 100),
            }]
        }
        "TriggerSkillByMagicType" => {
            vec![skill::effects::SkillEffect::TriggerSkillByMagicType {
                magic_types: value_at(params, "magicTypes", level)
                    .map(|v| v.split(';').filter_map(|t| t.trim().parse().ok()).collect())
                    .unwrap_or_default(),
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                // Java's default here is 0, which disables the
                // effect — unlike the damage twins' 1.
                skill_level: cx.int_param("skillLevel", 0),
                skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
                target_type: match value_at(params, "targetType", level) {
                    None => skill::target::TargetType::Target,
                    // Java's `getEnum` throws on a name it does not know,
                    // failing the effect.
                    Some(raw) => match super::target_type_from_name(raw) {
                        Some(t) => t,
                        None => return Some(Vec::new()),
                    },
                },
                replace: value_at(params, "replace", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "TriggerSkillBySkill" => {
            vec![skill::effects::SkillEffect::TriggerSkillBySkill {
                cast_skill_id: cx.int_param("castSkillId", 0),
                cast_skill_level: cx.int_param("castSkillLevel", 0),
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                skill_level: cx.int_param("skillLevel", 0),
                skill_level_scale_to: cx.int_param("skillLevelScaleTo", 0),
                target_type: match value_at(params, "targetType", level) {
                    None => skill::target::TargetType::Target,
                    Some(raw) => match super::target_type_from_name(raw) {
                        Some(t) => t,
                        None => return Some(Vec::new()),
                    },
                },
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
                trigger.target_type = skill::target::TargetType::Target;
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
                to_target: value_at(params, "isToTarget", level)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "TriggerSkillByDualRange" => {
            // `params.getInt("closeSkill")` / `("rangeSkill")` have no
            // default: a carrier without one fails to construct.
            let (Some(close), Some(range)) = (
                value_at(params, "closeSkill", level),
                value_at(params, "rangeSkill", level),
            ) else {
                return Some(Vec::new());
            };
            let (Ok(close), Ok(range)) = (close.trim().parse(), range.trim().parse()) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByDualRange {
                close_skill: (close, cx.int_param("closeSkillLevel", 1)),
                range_skill: (range, cx.int_param("rangeSkillLevel", 1)),
                distance: cx.int_param("distance", 120),
                adjust_level: value_at(params, "adjustLevel", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "ComboSkill" | "TriggerSkill" => {
            // `params.getInt("skillId")` has no default: a carrier without one
            // fails to construct.
            let Some(Ok(skill_id)) =
                value_at(params, "skillId", level).map(|v| v.trim().parse::<i32>())
            else {
                return Some(Vec::new());
            };
            let skill_level = cx.int_param("skillLevel", 1);
            if xml_name.as_str() == "ComboSkill" {
                vec![skill::effects::SkillEffect::ComboSkill {
                    skill: (skill_id, skill_level, cx.int_param("skillSubLevel", 0)),
                    check: cx.int_param("targetCheckSkillId", 0),
                    check2: cx.int_param("targetCheckSkillId2", 0),
                    // `<mode>` is lifted out of the params into `cx.mode`, which
                    // reads `"DIFF"` when absent — Java's `"DUAL"` default here.
                    mode: match cx.mode.as_str() {
                        "DUAL" | "DIFF" => skill::effects::ComboMode::Dual,
                        "TRIPLE" => skill::effects::ComboMode::Triple,
                        _ => skill::effects::ComboMode::Unchecked,
                    },
                    chance: cx.int_param("chance", 100),
                }]
            } else {
                vec![skill::effects::SkillEffect::TriggerSkill {
                    skill: (skill_id, skill_level),
                    target_type: match value_at(params, "targetType", level) {
                        None => skill::target::TargetType::Target,
                        Some(raw) => match super::target_type_from_name(raw) {
                            Some(t) => t,
                            None => return Some(Vec::new()),
                        },
                    },
                    adjust_level: value_at(params, "adjustLevel", level)
                        .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                }]
            }
        }
        "TriggerSkillByTargetType" => {
            // `params.getInt("allySkill")` / `("enemySkill")` have no default.
            let id =
                |key: &str| value_at(params, key, level).and_then(|v| v.trim().parse::<i32>().ok());
            let (Some(ally), Some(enemy)) = (id("allySkill"), id("enemySkill")) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByTargetType {
                ally: (ally, cx.int_param("allySkillLevel", 1)),
                enemy: (enemy, cx.int_param("enemySkillLevel", 1)),
            }]
        }
        "TriggerSkillWithDelay" => {
            // `"id,level;id,level"` (a bare id is level 1) and `"ms;ms"` (one
            // value applies to every skill). Java `Integer.parseInt`s every
            // piece, so a malformed one — an empty `delay` included — fails
            // the effect's construction.
            let raw = value_at(params, "triggerSkill", level).unwrap_or("");
            let mut skills = Vec::new();
            if !raw.is_empty() {
                for entry in java_split(raw, ';') {
                    let mut parts = entry.split(',');
                    let id = parts.next().and_then(|p| p.parse::<i32>().ok());
                    let lvl = match parts.next() {
                        None => Some(1),
                        Some(p) => p.parse::<i32>().ok(),
                    };
                    let (Some(id), Some(lvl)) = (id, lvl) else {
                        return Some(Vec::new());
                    };
                    skills.push((id, lvl));
                }
            }
            let mut delays = Vec::new();
            if !skills.is_empty() {
                let pieces = java_split(value_at(params, "delay", level).unwrap_or(""), ';');
                let parsed: Option<Vec<i32>> = pieces.iter().map(|p| p.parse().ok()).collect();
                let Some(parsed) = parsed else {
                    return Some(Vec::new());
                };
                delays = if parsed.len() == 1 {
                    vec![parsed[0]; skills.len()]
                } else {
                    parsed
                };
            }
            vec![skill::effects::SkillEffect::TriggerSkillWithDelay { skills, delays }]
        }
        "TriggerSkillByHpPercent" => {
            // `"id,id"`, each `Integer.parseInt`ed, empty pieces skipped.
            let ids = |key: &str| -> Option<Vec<i32>> {
                value_at(params, key, level)
                    .unwrap_or("")
                    .split(',')
                    .filter(|p| !p.is_empty())
                    .map(|p| p.parse().ok())
                    .collect()
            };
            let (Some(affected_by), Some(not_affected_by)) =
                (ids("isAffectedBySkillId"), ids("isNotAffectedBySkillId"))
            else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkillByHpPercent {
                skill: (cx.int_param("skillId", 0), cx.int_param("skillLevel", 1)),
                percent_from: cx.int_param("percentFrom", 0),
                percent_to: cx.int_param("percentTo", 100),
                affected_by,
                not_affected_by,
            }]
        }
        "TriggerSkillByStat" => {
            // `getEnum("stat", Stat.class)` has no default.
            let Some(stat) = value_at(params, "stat", level).and_then(Stat::from_xml) else {
                return Some(Vec::new());
            };
            // "minimum should be a positive number" — the constructor throws.
            let min = cx.int_param("min", 1);
            if min < 1 {
                return Some(Vec::new());
            }
            vec![skill::effects::SkillEffect::TriggerSkillByStat {
                stat,
                skill: (
                    cx.int_param("skillId", 0),
                    cx.int_param("skillLevel", 1),
                    cx.int_param("skillSubLevel", 0),
                ),
                min,
                max: cx.int_param("max", 9_999_999),
            }]
        }
        "TriggerSkillByCombatPower" => {
            // "minimum should be a positive number" — the constructor throws.
            let min = cx.int_param("min", 1);
            if min < 1 {
                return Some(Vec::new());
            }
            vec![skill::effects::SkillEffect::TriggerSkillByCombatPower {
                skill: (
                    cx.int_param("skillId", 0),
                    cx.int_param("skillLevel", 1),
                    cx.int_param("skillSubLevel", 0),
                ),
                min,
                max: cx.int_param("max", 9_999_999),
            }]
        }
        "CombatPower" => {
            // `mode="PER"` takes a share of the total at start; no dist
            // carrier uses it.
            if value_at(params, "mode", level).is_some_and(|m| m.trim() == "PER") {
                return Some(Vec::new());
            }
            vec![skill::effects::SkillEffect::CombatPower {
                amount: cx.int_param("amount", 0),
            }]
        }
        "TriggerSkillByMaxHp" => {
            let long = |key: &str, default: i64| {
                value_at(params, key, level)
                    .and_then(|v| v.trim().parse::<i64>().ok())
                    .unwrap_or(default)
            };
            vec![skill::effects::SkillEffect::TriggerSkillByMaxHp {
                skill: (cx.int_param("skillId", 0), cx.int_param("skillLevel", 1)),
                from: long("from", 0),
                to: long("to", i64::MAX),
            }]
        }
        "TriggerSkillByAvoid" => {
            vec![skill::effects::SkillEffect::TriggerSkillByAvoid {
                chance: cx.int_param("chance", 100),
                skill_id: cx.int_param("skillId", 0),
                skill_level: cx.int_param("skillLevel", 0),
                target_type: match value_at(params, "targetType", level) {
                    None => skill::target::TargetType::Target,
                    Some(raw) => match super::target_type_from_name(raw) {
                        Some(t) => t,
                        None => return Some(Vec::new()),
                    },
                },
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
                            crate::data::item_data::kinds::WeaponType::from_name(w.trim())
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
fn instance_type(raw: Option<&str>) -> Option<skill::effects::AttackerType> {
    use skill::effects::AttackerType;
    Some(match raw {
        None | Some("Creature") => AttackerType::Creature,
        Some("Playable") => AttackerType::Playable,
        Some("Player") => AttackerType::Player,
        Some("Attackable") => AttackerType::Attackable,
        Some(_) => return None,
    })
}

/// The constructor half both damage triggers share. `None` is Java's
/// `getEnum` throwing on an `attackerType` it does not know, which fails the
/// effect's construction; the dist names none.
fn damage_trigger(cx: &Cx<'_>) -> Option<skill::effects::DamageTrigger> {
    let text = |key: &str| value_at(cx.params, key, cx.level);
    let attacker_type = instance_type(text("attackerType"))?;
    let target_type = match text("targetType") {
        None => skill::target::TargetType::Self_,
        Some(raw) => super::target_type_from_name(raw)?,
    };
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

/// Java `String.split(regex)` for a one-character separator: the trailing
/// empty pieces are dropped, but an empty input still yields one `""`.
fn java_split(raw: &str, sep: char) -> Vec<&str> {
    let mut pieces: Vec<&str> = raw.split(sep).collect();
    while pieces.len() > 1 && pieces.last() == Some(&"") {
        pieces.pop();
    }
    pieces
}
