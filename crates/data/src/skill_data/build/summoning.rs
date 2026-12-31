use super::super::value_at;
use super::effect::Cx;
use crate::model::skill;
use commons::number::ToNumber;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);

    Some(match xml_name.as_str() {
        "SummonTrap" => vec![skill::effects::SkillEffect::SummonTrap {
            npc_id: param("npcId").unwrap_or(0.0).to_i32(),
            despawn_ms: param("despawnTime").unwrap_or(0.0).to_i32(),
        }],
        "TrapDetect" => match param("power") {
            Some(power) => vec![skill::effects::SkillEffect::TrapDetect {
                power: power.to_i32(),
            }],
            None => vec![],
        },
        "TrapRemove" => match param("power") {
            Some(power) => vec![skill::effects::SkillEffect::TrapRemove {
                power: power.to_i32(),
            }],
            None => vec![],
        },
        "SummonHallucination" => vec![skill::effects::SkillEffect::SummonHallucination {
            npc_id: cx.int_param("npcId", 0),
            npc_count: cx.int_param("npcCount", 1),
            despawn_ms: cx.int_param("despawnDelay", 20000),
        }],
        // `randomOffset` is read as a boolean, so the datapack's `40` means
        // false.
        "SummonNpc" => vec![skill::effects::SkillEffect::SummonNpc {
            npc_id: param("npcId").unwrap_or(0.0).to_i32(),
            npc_count: param("npcCount").unwrap_or(1.0).to_i32(),
            despawn_delay: param("despawnDelay").unwrap_or(0.0).to_i32(),
            single_instance: value_at(params, "singleInstance", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            summon_spawn: value_at(params, "isSummonSpawn", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        "Summon" => {
            let npc_id = cx.int_param("npcId", 0);
            if npc_id == 0 {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::Summon {
                    npc_id,
                    life_time: cx.int_param("lifeTime", 3600),
                    consume_item_id: cx.int_param("consumeItemId", 0),
                    consume_item_count: i64::from(cx.int_param("consumeItemCount", 1)),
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
                    consume_item_count: i64::from(cx.int_param("consumeItemCount", 1)),
                    summon_points: cx.int_param("summonPoints", 0),
                }]
            }
        }
        "SummonPet" => vec![skill::effects::SkillEffect::SummonPet],
        "UnsummonServitors" => vec![skill::effects::SkillEffect::UnsummonServitors],
        "Faceoff" => vec![skill::effects::SkillEffect::Faceoff],
        "DuelistFury" => vec![skill::effects::SkillEffect::DuelistFury],
        "ModifyVital" => match cx.parsed("type") {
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
        },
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
            cubic_id: param("cubicId").unwrap_or(-1.0).to_i32(),
            cubic_level: param("cubicLvl").unwrap_or(0.0).to_i32(),
        }],
        // Default -1: a negative chance means "always".
        "Unsummon" => vec![skill::effects::SkillEffect::Unsummon {
            chance: param("chance").unwrap_or(-1.0).to_i32(),
        }],
        // The item toll is charged to the target.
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
