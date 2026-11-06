//! Summons, servitors, cubics and the pet-side effects.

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
        // The EffectPoint totem spawner (Symbol of Noise 455, Day
        // of Doom 1422, Anti-summoning Field 1424; PLAN_G19_SYMBOLS.md).
        "SummonNpc" => {
            let flag = |key: &str| {
                value_at(params, key, level).is_some_and(|v| v.eq_ignore_ascii_case("true"))
            };
            // `skills`: `;`-separated `id[,level]`; a bad id throws in Java,
            // which fails the effect.
            let skills: Option<Vec<(i32, i32)>> = value_at(params, "skills", level)
                .map(|list| {
                    list.split(';')
                        .map(|entry| {
                            let mut it = entry.split(',');
                            let id = it.next()?.trim().parse().ok()?;
                            let lvl = match it.next() {
                                Some(l) => l.trim().parse().ok()?,
                                None => 1,
                            };
                            Some((id, lvl))
                        })
                        .collect()
                })
                .unwrap_or(Some(Vec::new()));
            let Some(skills) = skills else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::SummonNpc {
                npc_id: param("npcId").unwrap_or(0.0) as i32,
                npc_count: param("npcCount").unwrap_or(1.0) as i32,
                despawn_delay: param("despawnDelay").unwrap_or(0.0) as i32,
                options: skill::effects::SummonNpcOptions {
                    random_offset: flag("randomOffset"),
                    single_instance: flag("singleInstance"),
                    summon_on_target: flag("summonOnTarget"),
                    skill_delay: cx.int_param("skillDelay", 3000),
                    skills,
                },
            }]
        }
        "TeleportToSummon" => vec![skill::effects::SkillEffect::TeleportToSummon {
            summon_id: cx.int_param("summonId", 0),
            max_distance: param("distance").unwrap_or(-1.0),
        }],
        // Java throws on an empty `Summon` param set; here a
        // missing/zero `npcId` simply yields no effect, matching how
        // every other arm handles unusable params.
        "Summon" => {
            let npc_id = cx.int_param("npcId", 0);
            if npc_id == 0 {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::Summon {
                    npc_id,
                    life_time: cx.int_param("lifeTime", 0),
                    consume_item_id: cx.int_param("consumeItemId", 0),
                    consume_item_count: cx.int_param("consumeItemCount", 1) as i64,
                }]
            }
        }
        "SummonPet" => vec![skill::effects::SkillEffect::SummonPet],
        // `isClone` is not read: no skill on this dist sets it.
        "SummonShadow" => vec![skill::effects::SkillEffect::SummonShadow {
            npc_id: cx.int_param("npcId", 0),
            despawn_delay: cx.int_param("despawnDelay", 10000),
        }],
        "ShadowBlast" => vec![skill::effects::SkillEffect::ShadowBlast {
            skill_id: cx.int_param("skillId", 0),
            skill_level: cx.int_param("skillLevel", 0),
        }],
        "SummonGuardian" => vec![skill::effects::SkillEffect::SummonGuardian {
            npc_id: cx.int_param("npcId", 0),
            npc_count: cx.int_param("npcCount", 1),
            despawn_delay: cx.int_param("despawnDelay", 20000),
            single_instance: value_at(params, "singleInstance", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        // `summonId` and `castSkillId` are required, and `skillId`/`skillLevel`
        // are `;`-lists of one length; Java throws otherwise, which drops the
        // effect.
        "AssistOwnerCast" => {
            let int = |key: &str| value_at(params, key, level).and_then(|v| v.trim().parse().ok());
            let list = |key: &str| -> Option<Vec<i32>> {
                value_at(params, key, level)
                    .unwrap_or_default()
                    .split(';')
                    .map(|v| v.trim().parse().ok())
                    .collect()
            };
            let (Some(summon_id), Some(cast_skill_id), Some(ids), Some(levels)) = (
                int("summonId"),
                int("castSkillId"),
                list("skillId"),
                list("skillLevel"),
            ) else {
                return Some(Vec::new());
            };
            if ids.len() != levels.len() {
                return Some(Vec::new());
            }
            vec![skill::effects::SkillEffect::AssistOwnerCast {
                summon_id,
                cast_skill_id,
                skills: ids.into_iter().zip(levels).collect(),
                on_finish_cast: value_at(params, "onFinishCast", level)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "AssistOwnerAttack" => {
            let ids: Option<Vec<i32>> = value_at(params, "summonId", level)
                .and_then(|v| v.split(';').map(|id| id.trim().parse().ok()).collect());
            match ids {
                Some(summon_ids) => {
                    vec![skill::effects::SkillEffect::AssistOwnerAttack { summon_ids }]
                }
                None => Vec::new(),
            }
        }
        "UnsummonGuardiansOnExit" => vec![skill::effects::SkillEffect::UnsummonGuardiansOnExit],
        "Faceoff" => vec![skill::effects::SkillEffect::Faceoff],
        "CheapShot" => vec![skill::effects::SkillEffect::CheapShot],
        "BlockRush" => vec![skill::effects::SkillEffect::BlockRush],
        "ServitorShareSkills" => vec![skill::effects::SkillEffect::ServitorShareSkills],
        "Disarm" => vec![skill::effects::SkillEffect::Disarm],
        "HairAccessorySet" => vec![skill::effects::SkillEffect::HairAccessorySet],
        // `AddTeleportBookmarkSlot` is instant, and its one carrier, My
        // Teleport Extension (45473), is a passive: Java never runs a
        // passive's instant effects, so it never fires.
        "AddTeleportBookmarkSlot" => Vec::new(),
        "DisarmShield" => vec![skill::effects::SkillEffect::DisarmShield {
            chance: cx.int_param("chance", 100),
        }],
        "UnsummonCubic" => vec![skill::effects::SkillEffect::UnsummonCubic {
            cubic_id: cx.int_param("cubicId", -1),
        }],
        "SummonAgathion" => vec![skill::effects::SkillEffect::SummonAgathion {
            npc_id: cx.int_param("npcId", 0),
        }],
        "UnsummonAgathion" => vec![skill::effects::SkillEffect::UnsummonAgathion],
        "Ride" => vec![skill::effects::SkillEffect::Ride {
            npc_id: cx.int_param("npcId", 0),
        }],
        "SummonCubic" => vec![skill::effects::SkillEffect::SummonCubic {
            cubic_id: param("cubicId").unwrap_or(-1.0) as i32,
            cubic_level: param("cubicLvl").unwrap_or(0.0) as i32,
        }],
        // Java's default here is **-1**, not 100: a negative
        // chance means "always", which is what Erase relies on.
        "Unsummon" => vec![skill::effects::SkillEffect::Unsummon {
            chance: param("chance").unwrap_or(-1.0) as i32,
        }],
        // `CallPc.java`. `itemId`/`itemCount` are the Summon
        // Friend toll, charged to the **target**; the monster
        // half reads neither and every monster carrier omits
        // them, which is why they default to 0.
        "CallPc" => vec![skill::effects::SkillEffect::CallPc {
            item_id: cx.int_param("itemId", 0),
            item_count: value_at(params, "itemCount", level)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
        }],
        "CallParty" => vec![skill::effects::SkillEffect::CallParty],
        "ImmobilePetBuff" => vec![skill::effects::SkillEffect::ImmobilePetBuff],
        "Grow" => vec![skill::effects::SkillEffect::Grow],
        _ => return None,
    })
}
