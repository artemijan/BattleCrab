use super::effect::Cx;
use super::instance_id_set;
use crate::model::skill;
use crate::model::stats::{Stat, StatModifierType};
use commons::number::ToNumber;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        mode,
        groups,
        level,
        modifier_mode,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);

    Some(match xml_name.as_str() {
        "HealEffect" => cx.stat_mod_by_mode(Stat::HealEffect, Stat::HealEffectAdd),
        // `amount` instead of `power` drops the effect.
        "HpCpHeal" if super::value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::HpCpHeal {
                power: cx.param("power").unwrap_or(0.0),
            }]
        }
        "Heal" => vec![skill::effects::SkillEffect::Heal {
            power: param("power").unwrap_or(0.0),
        }],
        "HealPercent" => vec![skill::effects::SkillEffect::HealPercent {
            power: param("power").unwrap_or(0.0),
        }],
        "Cp" => param("amount")
            .map(|amount| skill::effects::SkillEffect::Cp {
                amount,
                percent: modifier_mode == StatModifierType::Per,
            })
            .into_iter()
            .collect(),
        "CpHealPercent" => param("power")
            .map_or_default(|power| vec![skill::effects::SkillEffect::CpHealPercent { power }]),
        "CpHeal" => vec![skill::effects::SkillEffect::CpHeal {
            power: param("power").unwrap_or(0.0),
        }],
        // Heals the caster, not the target.
        "HpByLevel" => param("power")
            .map_or_default(|power| vec![skill::effects::SkillEffect::HpByLevel { power }]),
        // A raw HP change with no heal formula or healing stats; `PER` is a
        // share of max HP.
        "Hp" => vec![skill::effects::SkillEffect::Hp {
            amount: param("amount").unwrap_or(0.0),
            percent: mode == "PER",
        }],
        "Mp" => vec![skill::effects::SkillEffect::MpRestore {
            amount: param("amount").unwrap_or(0.0),
            percent: modifier_mode == StatModifierType::Per,
        }],
        "ManaHeal" => vec![skill::effects::SkillEffect::ManaHeal {
            power: param("power").unwrap_or(0.0),
        }],
        "ManaHealByLevel" => vec![skill::effects::SkillEffect::ManaHealByLevel {
            power: param("power").unwrap_or(0.0),
        }],
        "ManaHealPercent" => vec![skill::effects::SkillEffect::ManaHealPercent {
            power: param("power").unwrap_or(0.0),
        }],
        "RebalanceHP" => vec![skill::effects::SkillEffect::RebalanceHp],
        "RebalanceHPSummon" => vec![skill::effects::SkillEffect::RebalanceHpSummon],
        "SacrificeSummon" => vec![skill::effects::SkillEffect::SacrificeSummon],
        "Recovery" => vec![skill::effects::SkillEffect::Recovery],
        "AttackBehind" => vec![skill::effects::SkillEffect::AttackBehind],
        "TeleportToPlayer" => vec![skill::effects::SkillEffect::TeleportToPlayer],
        "CallTargetParty" => vec![skill::effects::SkillEffect::CallTargetParty],
        "GiveItemByExp" => vec![skill::effects::SkillEffect::GiveItemByExp {
            exp: param("exp").unwrap_or(0.0).to_i64(),
            item_id: cx.int_param("itemId", 0),
        }],
        "CreateItem" => vec![skill::effects::SkillEffect::CreateItem {
            recipe_level: cx.int_param("value", 0),
        }],
        "CreateCommonItem" => vec![skill::effects::SkillEffect::CreateCommonItem {
            recipe_level: cx.int_param("value", 0),
        }],
        "HpCpHealCritical" => vec![skill::effects::SkillEffect::HpCpHealCritical],
        "ProtectDeathPenalty" => vec![skill::effects::SkillEffect::ProtectDeathPenalty],
        "RemoveEquipPenalty" => vec![skill::effects::SkillEffect::RemoveEquipPenalty],
        "DetectHiddenObjects" => vec![skill::effects::SkillEffect::DetectHiddenObjects],
        "ChangeFishingMastery" => vec![skill::effects::SkillEffect::ChangeFishingMastery],
        "AddTeleportBookmarkSlot" => vec![skill::effects::SkillEffect::AddTeleportBookmarkSlot {
            amount: cx.int_param("amount", 0),
        }],
        "FlipBlock" => vec![skill::effects::SkillEffect::FlipBlock],
        "AddPcCafePoints" => vec![skill::effects::SkillEffect::AddPcCafePoints {
            amount: cx.int_param("amount", 0),
        }],
        "Feed" => vec![skill::effects::SkillEffect::Feed {
            normal: param("normal").unwrap_or(0.0).to_i32(),
            ride: param("ride").unwrap_or(0.0).to_i32(),
            wyvern: param("wyvern").unwrap_or(0.0).to_i32(),
        }],
        "Resurrection" => {
            vec![skill::effects::SkillEffect::Resurrection {
                power: cx.int_param("power", 0),
                hp_percent: cx.int_param("hpPercent", 0),
                mp_percent: cx.int_param("mpPercent", 0),
                cp_percent: cx.int_param("cpPercent", 0),
            }]
        }
        "ResurrectionSpecial" => {
            let instance_ids = instance_id_set(params, level);
            vec![skill::effects::SkillEffect::ResurrectionSpecial {
                power: param("power").unwrap_or(0.0).to_i32(),
                hp_percent: param("hpPercent").unwrap_or(0.0).to_i32(),
                mp_percent: param("mpPercent").unwrap_or(0.0).to_i32(),
                cp_percent: param("cpPercent").unwrap_or(0.0).to_i32(),
                instance_ids,
            }]
        }
        "Restoration" => match (param("itemId"), param("itemCount")) {
            (Some(item_id), Some(item_count)) => {
                vec![skill::effects::SkillEffect::GiveItem {
                    item_id: item_id.to_i32(),
                    item_count: item_count.to_i64(),
                    item_enchant_level: param("itemEnchantmentLevel").unwrap_or(0.0).to_i32(),
                }]
            }
            _ => Vec::new(),
        },
        "RestorationRandom" => vec![skill::effects::SkillEffect::GiveItemRandom {
            groups: groups.clone(),
        }],
        "AbsorbDamage" => vec![skill::effects::SkillEffect::AbsorbDamage {
            damage: cx.param("damage").unwrap_or(0.0),
            per: super::value_at(params, "mode", level) == Some("PER"),
        }],
        "CheatDeath" => {
            // `id[,level];…`, level 1 when left out.
            let trigger_skills = super::value_at(params, "triggerSkill", level)
                .unwrap_or("")
                .split(';')
                .filter(|s| !s.is_empty())
                .map(|s| match s.split_once(',') {
                    Some((id, lvl)) => Some((id.trim().parse().ok()?, lvl.trim().parse().ok()?)),
                    None => Some((s.trim().parse().ok()?, 1)),
                })
                .collect::<Option<Vec<(i32, i32)>>>();
            let Some(trigger_skills) = trigger_skills else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::CheatDeath {
                hp: cx.int_param("hp", -1),
                mp: cx.int_param("mp", -1),
                cp: cx.int_param("cp", -1),
                hp_percent: cx.int_param("hpPercent", -1),
                mp_percent: cx.int_param("mpPercent", -1),
                cp_percent: cx.int_param("cpPercent", -1),
                removed: super::value_at(params, "removed", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
                trigger_skills,
            }]
        }
        _ => return None,
    })
}
