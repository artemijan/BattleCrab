//! Heal, mana, CP and the restore/resurrect effects.

use super::super::value_at;
use super::effect::Cx;
use crate::model::skill;
use crate::model::stats::{Stat, StatModifierType};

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
        // Poison/bleed damage-over-time (e.g. Curse Poison 1168).
        // Java always creates the effect and reads `power`/`ticks`
        // (`ticks` is a scalar child → level-0 fallback); `canKill`
        // defaults false. Without this arm the effect fell through
        // to `EFFECT_REGISTRY`, wasn't found, and got dropped — the
        // debuff landed but never dealt damage.
        // Periodic HP / MP effects riding the same tick chain as DamOverTime.
        // `HealEffect` scales the healing its bearer *receives* — a two-stat
        // AbstractStatEffect like CriticalDamage: PER feeds the multiplier,
        // DIFF the flat addend.
        "HealEffect" => cx.stat_mod_by_mode(Stat::HealEffect, Stat::HealEffectAdd),
        // `amount` instead of `power` throws in the constructor.
        "HpCpHeal" if super::super::value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::HpCpHeal {
                power: cx.param("power").unwrap_or(0.0),
            }]
        }
        "Heal" => vec![skill::effects::SkillEffect::Heal {
            power: param("power").unwrap_or(0.0),
        }],
        // Miracle (1426), Benediction (1271), Restore Life (1258),
        // Revival (181), Touch of Life (341): without this arm the
        // effect fell through to `EFFECT_REGISTRY`, wasn't found,
        // and the heal amount was silently 0.
        "HealPercent" => vec![skill::effects::SkillEffect::HealPercent {
            power: param("power").unwrap_or(0.0),
        }],
        // Instant CP change (Braveheart, Wrath, Touch of Death).
        "Cp" => param("amount")
            .map(|amount| skill::effects::SkillEffect::Cp {
                amount,
                percent: modifier_mode == StatModifierType::Per,
            })
            .into_iter()
            .collect(),
        // `CpHealPercent` — a share of **max CP**, clamped by
        // `getMaxRecoverableCp()`. `power == 100` is the full
        // pool (Java special-cases it to the same number).
        "CpHealPercent" => param("power")
            .map(|power| vec![skill::effects::SkillEffect::CpHealPercent { power }])
            .unwrap_or_default(),
        "CpHeal" => vec![skill::effects::SkillEffect::CpHeal {
            power: param("power").unwrap_or(0.0),
        }],
        // `HpByLevel` heals the **effector**, not the effected
        // — Life Scavenge (46) and Corpse Life Drain (1151) top
        // the *caster* up off a corpse.
        "HpByLevel" => param("power")
            .map(|power| vec![skill::effects::SkillEffect::HpByLevel { power }])
            .unwrap_or_default(),
        // `Hp.java` — a raw instant HP change, not a `Heal`:
        // no `calcHeal`, no healing-stat scaling, no overheal
        // message. `DIFF` is a flat amount, `PER` a share of
        // **max** HP.
        "Hp" => vec![skill::effects::SkillEffect::Hp {
            amount: param("amount").unwrap_or(0.0),
            percent: mode == "PER",
        }],
        // Java's `Mp` handler reads `amount`/`mode`, not `power`.
        "Mp" => vec![skill::effects::SkillEffect::MpRestore {
            amount: param("amount").unwrap_or(0.0),
            percent: modifier_mode == StatModifierType::Per,
        }],
        // The MP-restore family. All four are instant effects that
        // differ only in how the amount is computed; the shared
        // apply path lives in `restore_mp`.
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
        // Empty in Java — see the variant.
        "Recovery" => vec![skill::effects::SkillEffect::Recovery],
        "AttackBehind" => vec![skill::effects::SkillEffect::AttackBehind],
        "TeleportToPlayer" => vec![skill::effects::SkillEffect::TeleportToPlayer],
        "CallTargetParty" => vec![skill::effects::SkillEffect::CallTargetParty],
        "GiveItemByExp" => vec![skill::effects::SkillEffect::GiveItemByExp {
            exp: param("exp").unwrap_or(0.0) as i64,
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
        // Pet food (Wolf Food 2048, etc.). Without this arm the
        // food item was consumed and restored nothing.
        "Feed" => vec![skill::effects::SkillEffect::Feed {
            normal: param("normal").unwrap_or(0.0) as i32,
            ride: param("ride").unwrap_or(0.0) as i32,
            wyvern: param("wyvern").unwrap_or(0.0) as i32,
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
            // `instanceId` is a `;` list; Java keeps it in a set.
            let mut instance_ids: Vec<i32> = value_at(params, "instanceId", level)
                .map(|v| {
                    v.split(';')
                        .filter_map(|id| id.trim().parse().ok())
                        .collect()
                })
                .unwrap_or_default();
            instance_ids.sort_unstable();
            instance_ids.dedup();
            vec![skill::effects::SkillEffect::ResurrectionSpecial {
                power: param("power").unwrap_or(0.0) as i32,
                hp_percent: param("hpPercent").unwrap_or(0.0) as i32,
                mp_percent: param("mpPercent").unwrap_or(0.0) as i32,
                cp_percent: param("cpPercent").unwrap_or(0.0) as i32,
                instance_ids,
            }]
        }
        "Restoration" => match (param("itemId"), param("itemCount")) {
            (Some(item_id), Some(item_count)) => {
                vec![skill::effects::SkillEffect::GiveItem {
                    item_id: item_id as i32,
                    item_count: item_count as i64,
                    item_enchant_level: param("itemEnchantmentLevel").unwrap_or(0.0) as i32,
                }]
            }
            _ => Vec::new(),
        },
        "RestorationRandom" => vec![skill::effects::SkillEffect::GiveItemRandom {
            groups: groups.clone(),
        }],
        "AbsorbDamage" => vec![skill::effects::SkillEffect::AbsorbDamage {
            damage: cx.param("damage").unwrap_or(0.0),
            per: super::super::value_at(params, "mode", level) == Some("PER"),
        }],
        "CheatDeath" => {
            // `triggerSkill`: `id[,level];…`, level 1 when left out; a bad
            // number throws in Java.
            let trigger_skills = super::super::value_at(params, "triggerSkill", level)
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
                removed: super::super::value_at(params, "removed", level)
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")),
                trigger_skills,
            }]
        }
        _ => return None,
    })
}
