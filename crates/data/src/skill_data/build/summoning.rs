//! Summons, servitors, cubics and the pet-side effects.

use super::super::value_at;
use super::effect::Cx;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);

    Some(match xml_name.as_str() {
        // The EffectPoint totem spawner (Symbol of Noise 455, Day
        // of Doom 1422, Anti-summoning Field 1424; PLAN_G19_SYMBOLS.md).
        // The Kamael traps (`game_loop::skills::trap`).
        "SummonTrap" => vec![skill::effects::SkillEffect::SummonTrap {
            npc_id: param("npcId").unwrap_or(0.0) as i32,
            despawn_ms: param("despawnTime").unwrap_or(0.0) as i32,
        }],
        // Java throws on an empty param set; no `power`, no effect.
        "TrapDetect" => match param("power") {
            Some(power) => vec![skill::effects::SkillEffect::TrapDetect {
                power: power as i32,
            }],
            None => vec![],
        },
        "TrapRemove" => match param("power") {
            Some(power) => vec![skill::effects::SkillEffect::TrapRemove {
                power: power as i32,
            }],
            None => vec![],
        },
        "SummonHallucination" => vec![skill::effects::SkillEffect::SummonHallucination {
            npc_id: cx.int_param("npcId", 0),
            npc_count: cx.int_param("npcCount", 1),
            despawn_ms: cx.int_param("despawnDelay", 20000),
        }],
        // `randomOffset` is read with `getBoolean`, and the dist's three
        // carriers give it `40`, which parses as `false`; `aggressive` is
        // the unported Decoy branch's.
        "SummonNpc" => vec![skill::effects::SkillEffect::SummonNpc {
            npc_id: param("npcId").unwrap_or(0.0) as i32,
            npc_count: param("npcCount").unwrap_or(1.0) as i32,
            despawn_delay: param("despawnDelay").unwrap_or(0.0) as i32,
            single_instance: value_at(params, "singleInstance", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            summon_spawn: value_at(params, "isSummonSpawn", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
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
                    life_time: cx.int_param("lifeTime", 3600),
                    consume_item_id: cx.int_param("consumeItemId", 0),
                    consume_item_count: cx.int_param("consumeItemCount", 1) as i64,
                }]
            }
        }
        "SummonMulti" => {
            let npc_id = cx.int_param("npcId", 0);
            if npc_id == 0 {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::SummonMulti {
                    npc_id,
                    life_time: cx.int_param("lifeTime", 3600),
                    consume_item_id: cx.int_param("consumeItemId", 0),
                    consume_item_count: cx.int_param("consumeItemCount", 1) as i64,
                    summon_points: cx.int_param("summonPoints", 0),
                }]
            }
        }
        "SummonPet" => vec![skill::effects::SkillEffect::SummonPet],
        "UnsummonServitors" => vec![skill::effects::SkillEffect::UnsummonServitors],
        "Faceoff" => vec![skill::effects::SkillEffect::Faceoff],
        "DuelistFury" => vec![skill::effects::SkillEffect::DuelistFury],
        // `getEnum("type")` has no default: no type, no effect.
        "ModifyVital" => {
            let mode = match value_at(params, "type", level) {
                Some("DIFF") => Some(skill::effects::VitalModify::Diff),
                Some("SET") => Some(skill::effects::VitalModify::Set),
                Some("PER") => Some(skill::effects::VitalModify::Per),
                _ => None,
            };
            match mode {
                Some(mode) => {
                    let unset = if mode == skill::effects::VitalModify::Set {
                        -1
                    } else {
                        0
                    };
                    vec![skill::effects::SkillEffect::ModifyVital {
                        mode,
                        hp: cx.int_param("hp", unset),
                        mp: cx.int_param("mp", unset),
                        cp: cx.int_param("cp", unset),
                    }]
                }
                None => Vec::new(),
            }
        }
        "CheapShot" => vec![skill::effects::SkillEffect::CheapShot],
        "HairAccessorySet" => vec![skill::effects::SkillEffect::HairAccessorySet],
        "Disarm" => vec![skill::effects::SkillEffect::Disarm],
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
