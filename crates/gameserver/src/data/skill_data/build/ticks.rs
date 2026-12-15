//! Over-time effects and the rest states that tick with them.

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
    let param = |key: &str| cx.param(key);
    let _stat_mod = |stat: Stat, amount: f64| cx.stat_mod(stat, amount);

    Some(match xml_name.as_str() {
        // `ticks` is a required `getInt`.
        "SkillTurningOverTime" => {
            match value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()) {
                Some(ticks) => vec![skill::effects::SkillEffect::SkillTurningOverTime {
                    chance: cx.int_param("chance", 100),
                    static_chance: value_at(params, "staticChance", level) == Some("true"),
                    ticks,
                }],
                None => Vec::new(),
            }
        }
        "DamOverTime" => vec![skill::effects::SkillEffect::DamOverTime {
            power: param("power").unwrap_or(0.0),
            ticks: param("ticks").unwrap_or(0.0) as i32,
            can_kill: value_at(params, "canKill", level) == Some("true"),
        }],
        // `power` and `ticks` are mandatory, and an `amount` throws.
        "DamOverTimePercent" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if value_at(params, "amount", level).is_none() => {
                    vec![skill::effects::SkillEffect::DamOverTimePercent {
                        power,
                        ticks,
                        can_kill: value_at(params, "canKill", level) == Some("true"),
                    }]
                }
                _ => Vec::new(),
            }
        }
        // `power` defaults to 0, `ticks` is mandatory, an `amount` throws.
        "MagicalDamageOverTime" => {
            match value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()) {
                Some(ticks) if value_at(params, "amount", level).is_none() => {
                    vec![skill::effects::SkillEffect::MagicalDamageOverTime {
                        power: param("power").unwrap_or(0.0),
                        ticks,
                        can_kill: value_at(params, "canKill", level) == Some("true"),
                    }]
                }
                _ => Vec::new(),
            }
        }
        "ManaDamOverTime" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::ManaDamOverTime { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        // `partyBuffSkillId` and `ticks` are mandatory.
        "Synergy" => {
            let slots = |key: &str| -> Vec<String> {
                value_at(params, key, level)
                    .map(|v| {
                        v.split(';')
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            match (
                value_at(params, "partyBuffSkillId", level).and_then(|v| v.parse::<i32>().ok()),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(party_buff_skill_id), Some(ticks)) => {
                    vec![skill::effects::SkillEffect::Synergy {
                        required_slots: slots("requiredSlots"),
                        optional_slots: slots("optionalSlots"),
                        party_buff_skill_id,
                        skill_level_scale_to: cx.int_param("skillLevelScaleTo", 1),
                        min_slot: cx.int_param("minSlot", 2),
                        ticks,
                    }]
                }
                _ => Vec::new(),
            }
        }
        // `CallSkillOnActionTime.java`: `skillLevel` defaults to 1, `ticks`
        // is mandatory.
        "CallSkillOnActionTime" => {
            match (
                param("skillId"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(skill_id), Some(ticks)) if skill_id > 0.0 && ticks > 0 => {
                    vec![skill::effects::SkillEffect::CallSkillOnActionTime {
                        skill_id: skill_id as i32,
                        skill_level: param("skillLevel").unwrap_or(1.0) as i32,
                        ticks,
                    }]
                }
                _ => Vec::new(),
            }
        }
        "HealOverTime" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::HealOverTime { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        "ManaHealOverTime" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::ManaHealOverTime { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        // `Relax` — the seated MP-upkeep toggle (skill 226).
        "Relax" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::Relax { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        "ChameleonRest" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::ChameleonRest { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        _ => return None,
    })
}
