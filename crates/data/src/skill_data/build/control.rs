use super::super::{FEAR_TICKS, value_at};
use super::effect::Cx;
use super::{id_list, semicolon_list};
use crate::model::skill;
use commons::number::ToNumber;
use commons::util::parse_list;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);

    Some(match xml_name.as_str() {
        "BlockChat" => vec![skill::effects::SkillEffect::BlockChat],
        "BlockParty" => vec![skill::effects::SkillEffect::BlockParty],
        "BlockAction" => {
            let blocked_actions = parse_list(
                value_at(params, "blockedActions", level).unwrap_or_default(),
                ',',
            );
            vec![skill::effects::SkillEffect::BlockAction { blocked_actions }]
        }
        "BlockActions" => {
            let allowed_skills = id_list(params, "allowedSkills", level);
            vec![skill::effects::SkillEffect::BlockActions { allowed_skills }]
        }
        "Root" => vec![skill::effects::SkillEffect::Root],
        "Mute" => vec![skill::effects::SkillEffect::Mute],
        "PhysicalMute" => vec![skill::effects::SkillEffect::PhysicalMute],
        "PhysicalDamageMute" => vec![skill::effects::SkillEffect::PhysicalDamageMute],
        "DebuffBlock" => vec![skill::effects::SkillEffect::DebuffBlock],
        "BuffBlock" => vec![skill::effects::SkillEffect::BuffBlock],
        "Untargetable" => vec![skill::effects::SkillEffect::Untargetable],
        "DisableTargeting" => vec![skill::effects::SkillEffect::DisableTargeting],
        "BlockResurrection" => vec![skill::effects::SkillEffect::BlockResurrection],
        "BlockEscape" => vec![skill::effects::SkillEffect::BlockEscape],
        "AbnormalShield" => vec![skill::effects::SkillEffect::AbnormalShield {
            times: cx.int_param("times", -1),
        }],
        "BlockControl" => vec![skill::effects::SkillEffect::BlockControl],
        "BlockMove" => vec![skill::effects::SkillEffect::BlockMove],
        "Fear" => vec![skill::effects::SkillEffect::Fear { ticks: FEAR_TICKS }],
        "Confuse" => vec![skill::effects::SkillEffect::Confuse {
            chance: cx.int_param("chance", 100),
        }],
        "Distrust" => vec![skill::effects::SkillEffect::Distrust],
        "ResistSkill" => {
            let mut skills = Vec::new();
            for i in 1.. {
                let id = cx.int_param(&format!("skillId{i}"), 0);
                if id == 0 {
                    break;
                }
                skills.push((id, cx.int_param(&format!("skillLevel{i}"), 0)));
            }
            if skills.is_empty() {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::ResistSkill { skills }]
            }
        }
        "TriggerSkillByHpPercent" => vec![skill::effects::SkillEffect::TriggerSkillByHpPercent {
            skill: (cx.int_param("skillId", 0), cx.int_param("skillLevel", 1)),
            percent_from: cx.int_param("percentFrom", 0),
            percent_to: cx.int_param("percentTo", 100),
        }],
        "BlockSkill" => {
            let magic_types = id_list(params, "magicTypes", level);
            let skill_ids = id_list(params, "skillIds", level);
            if magic_types.is_empty() && skill_ids.is_empty() {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::BlockSkill {
                    magic_types,
                    skill_ids,
                }]
            }
        }
        "DisableSkill" => match value_at(params, "disable", level) {
            Some(v) => vec![skill::effects::SkillEffect::DisableSkill {
                skill_ids: parse_list(v, ';'),
            }],
            None => Vec::new(),
        },
        "TransferHate" => vec![skill::effects::SkillEffect::TransferHate {
            chance: cx.int_param("chance", 100),
        }],
        "Disarmor" => {
            let slot =
                crate::item_data::slot_mask(value_at(params, "slot", level).unwrap_or("chest"));
            if slot == crate::item_data::SLOT_NONE {
                Vec::new()
            } else {
                vec![skill::effects::SkillEffect::Disarmor { slot }]
            }
        }
        "Compelling" => vec![skill::effects::SkillEffect::Compelling],
        "BlinkSwap" => vec![skill::effects::SkillEffect::BlinkSwap],
        "ConvertItem" => vec![skill::effects::SkillEffect::ConvertItem],
        "CallRandomSkill" => value_at(params, "skills", level)
            .unwrap_or("")
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|pair| {
                let (id, lvl) = pair.split_once(',')?;
                Some((id.trim().parse().ok()?, lvl.trim().parse().ok()?))
            })
            .collect::<Option<Vec<(i32, i32)>>>()
            .filter(|skills| !skills.is_empty())
            .map_or_default(|skills| vec![skill::effects::SkillEffect::CallRandomSkill { skills }]),
        "ReplaceSkillBySkill" => match (
            value_at(params, "existingSkillId", level).and_then(|v| v.parse().ok()),
            value_at(params, "replacementSkillId", level).and_then(|v| v.parse().ok()),
        ) {
            (Some(existing_id), Some(replacement_id)) => {
                vec![skill::effects::SkillEffect::ReplaceSkillBySkill {
                    existing_id,
                    existing_level: cx.int_param("existingSkillLevel", -1),
                    replacement_id,
                    replacement_level: cx.int_param("replacementSkillLevel", -1),
                }]
            }
            _ => Vec::new(),
        },
        "AirBind" => vec![skill::effects::SkillEffect::AirBind],
        "Betray" => vec![skill::effects::SkillEffect::Betray],
        "FakeDeath" => vec![skill::effects::SkillEffect::FakeDeath {
            power: param("power").unwrap_or(0.0),
            ticks: cx.int_param("ticks", 0),
        }],
        "SilentMove" => vec![skill::effects::SkillEffect::SilentMove],
        "KnockBack" => {
            use crate::enums::FlyType;
            let knock_down = value_at(params, "knockDown", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true"));
            vec![skill::effects::SkillEffect::KnockBack {
                distance: cx.int_param("distance", 50),
                knock_down,
                timing: skill::effects::FlyTiming {
                    speed: cx.int_param("speed", 0),
                    delay: cx.int_param("delay", 0),
                    animation_speed: cx.int_param("animationSpeed", 0),
                },
                fly_type: cx.parsed("type").unwrap_or(if knock_down {
                    FlyType::PushDownHorizontal
                } else {
                    FlyType::PushHorizontal
                }),
            }]
        }
        "PullBack" => {
            let speed = cx.int_param("speed", 0);
            vec![skill::effects::SkillEffect::PullBack {
                fly_type: cx
                    .parsed("type")
                    .unwrap_or(crate::enums::FlyType::WarpForward),
                timing: skill::effects::FlyTiming {
                    speed,
                    delay: cx.int_param("delay", speed),
                    animation_speed: cx.int_param("animationSpeed", 0),
                },
            }]
        }
        "Blink" => vec![skill::effects::SkillEffect::Blink {
            angle: cx.int_param("angle", 0),
            range: cx.int_param("range", 0),
            fly_type: cx.parsed("flyType").unwrap_or(crate::enums::FlyType::Dummy),
            timing: skill::effects::FlyTiming {
                speed: cx.int_param("speed", 0),
                delay: cx.int_param("delay", 0),
                animation_speed: cx.int_param("animationSpeed", 0),
            },
        }],
        "Hide" => vec![skill::effects::SkillEffect::Hide],
        "Detection" => vec![skill::effects::SkillEffect::Detection],
        "Bluff" => vec![skill::effects::SkillEffect::Bluff {
            chance: cx.int_param("chance", 100),
        }],
        "BlockAbnormalSlot" => {
            let slots = semicolon_list(params, "slot", level);
            if slots.is_empty() {
                return Some(Vec::new());
            }
            vec![skill::effects::SkillEffect::BlockAbnormalSlot { slots }]
        }
        "ChangeBody" => vec![skill::effects::SkillEffect::ChangeBody {
            templates: value_at(params, "templates", level)
                .unwrap_or_default()
                .split(';')
                .filter_map(|row| {
                    let mut it = row.split(',').map(|v| v.trim().parse::<i32>().ok());
                    Some((it.next()??, it.next()??, it.next()??))
                })
                .collect(),
        }],
        "Transformation" => match param("transformationId") {
            Some(id) if id != 0.0 => vec![skill::effects::SkillEffect::Transform {
                transformation_id: id.to_i32(),
            }],
            _ => Vec::new(),
        },
        _ => return None,
    })
}
