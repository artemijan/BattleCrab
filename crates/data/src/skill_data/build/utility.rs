use super::super::value_at;
use super::effect::Cx;
use super::instance_id_set;
use crate::model::skill;
use crate::model::skill::effects::EscapeDest;
use crate::model::skill::target::TargetType;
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
        "Escape" if cx.parsed::<EscapeDest>("escapeType").is_some() => cx
            .parsed("escapeType")
            .map_or_default(|dest| vec![skill::effects::SkillEffect::Escape { dest }]),
        "Teleport" => vec![skill::effects::SkillEffect::Teleport {
            x: param("x").unwrap_or(0.0).to_i32(),
            y: param("y").unwrap_or(0.0).to_i32(),
            z: param("z").unwrap_or(0.0).to_i32(),
        }],
        "TeleportToTarget" => vec![skill::effects::SkillEffect::TeleportToTarget],
        "EnableCloak" => vec![skill::effects::SkillEffect::EnableCloak],
        "IgnoreDeath" => vec![skill::effects::SkillEffect::IgnoreDeath],
        "BlockLifeDrain" => vec![skill::effects::SkillEffect::BlockLifeDrain],
        "ClassChange" => vec![skill::effects::SkillEffect::ClassChange {
            index: cx.int_param("index", 0),
        }],
        "TeleportToNpc" if value_at(params, "npcId", level).is_none() => vec![],
        "TeleportToNpc" => vec![skill::effects::SkillEffect::TeleportToNpc {
            npc_id: cx.int_param("npcId", 0),
            party: value_at(params, "party", level).is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        "TrackLimitedSkill" => vec![skill::effects::SkillEffect::TrackLimitedSkill],
        "LimitSkill" => vec![skill::effects::SkillEffect::LimitSkill],
        "AddSkillBySkill" => vec![skill::effects::SkillEffect::AddSkillBySkill {
            existing_id: cx.int_param("existingSkillId", 0),
            existing_level: cx.int_param("existingSkillLevel", 0),
            added_id: cx.int_param("addedSkillId", 0),
            added_level: cx.int_param("addedSkillLevel", 0),
        }],
        "GiveFame" => vec![skill::effects::SkillEffect::GiveFame {
            fame: cx.int_param("fame", 0),
        }],
        "RecoverVitalityInPeaceZone" => {
            vec![skill::effects::SkillEffect::RecoverVitalityInPeaceZone {
                amount: cx.param("amount").unwrap_or(0.0),
                ticks: cx.int_param("ticks", 10),
            }]
        }
        "CrystalGradeModify" => vec![skill::effects::SkillEffect::CrystalGradeModify {
            amount: cx.int_param("amount", 0),
        }],
        "FlyAway" => match value_at(params, "radius", level).and_then(|v| v.parse().ok()) {
            Some(radius) => vec![skill::effects::SkillEffect::FlyAway { radius }],
            None => Vec::new(),
        },
        "TeleportToSummon" => vec![skill::effects::SkillEffect::TeleportToSummon {
            max_distance: param("distance").unwrap_or(-1.0),
        }],
        "GiveSp" => vec![skill::effects::SkillEffect::GiveSp {
            sp: param("sp").unwrap_or(0.0).to_i64(),
        }],
        "PkCount" => vec![skill::effects::SkillEffect::PkCount {
            amount: param("amount").unwrap_or(0.0).to_i32(),
        }],
        "KarmaCount" => match value_at(params, "mode", level).unwrap_or("DIFF") {
            mode @ ("DIFF" | "RESET") => vec![skill::effects::SkillEffect::KarmaCount {
                amount: param("amount").unwrap_or(0.0).to_i32(),
                reset: mode == "RESET",
            }],
            _ => vec![],
        },
        "GiveXp" => vec![skill::effects::SkillEffect::GiveXp {
            xp: param("xp").unwrap_or(0.0).to_i64(),
            level: param("level").unwrap_or(0.0).to_i32(),
            percentage: param("percentage").unwrap_or(0.0),
        }],
        "ReuseSkillById" => vec![skill::effects::SkillEffect::ReuseSkillById {
            skill_id: param("skillId").unwrap_or(0.0).to_i32(),
            amount: param("amount").unwrap_or(0.0).to_i32(),
        }],
        "RefuelAirship" => vec![skill::effects::SkillEffect::RefuelAirship {
            value: param("value").unwrap_or(0.0).to_i32(),
        }],
        "VitalityPointUp" => vec![skill::effects::SkillEffect::VitalityPointUp {
            value: param("value").unwrap_or(0.0).to_i32(),
        }],
        "ResetInstanceEntry" => {
            let instance_ids = instance_id_set(params, level);
            vec![skill::effects::SkillEffect::ResetInstanceEntry { instance_ids }]
        }
        "GiveRecommendation" => match param("amount") {
            Some(amount) if amount != 0.0 => {
                vec![skill::effects::SkillEffect::GiveRecommendation {
                    amount: amount.to_i32(),
                }]
            }
            _ => Vec::new(),
        },
        "SetSkill" => vec![skill::effects::SkillEffect::SetSkill {
            skill_id: cx.int_param("skillId", 0),
            skill_level: cx.int_param("skillLevel", 1),
        }],
        "ChangeFace" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::Face,
            value: param("value").unwrap_or(0.0).to_i32(),
        }],
        "ChangeHairStyle" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::HairStyle,
            value: param("value").unwrap_or(0.0).to_i32(),
        }],
        "ChangeHairColor" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::HairColor,
            value: param("value").unwrap_or(0.0).to_i32(),
        }],
        "SendSystemMessageToClan" => i16::try_from(param("id").unwrap_or(0.0).to_i32())
            .ok()
            .map(|message_id| skill::effects::SkillEffect::SendSystemMessageToClan { message_id })
            .into_iter()
            .collect(),
        "OpenDoor" => vec![skill::effects::SkillEffect::OpenDoor {
            chance: param("chance").unwrap_or(0.0).to_i32(),
            is_item: value_at(params, "isItem", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        "OpenChest" => vec![skill::effects::SkillEffect::OpenChest],
        "OpenCommonRecipeBook" => {
            vec![skill::effects::SkillEffect::OpenRecipeBook { dwarven: false }]
        }
        "OpenDwarfRecipeBook" => {
            vec![skill::effects::SkillEffect::OpenRecipeBook { dwarven: true }]
        }
        "HeadquarterCreate" => {
            vec![skill::effects::SkillEffect::CreateHeadquarter {
                advanced: value_at(params, "isAdvanced", level)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        "TakeCastleStart" => vec![skill::effects::SkillEffect::TakeCastleStart],
        "TakeFort" => vec![skill::effects::SkillEffect::TakeFort],
        "TakeFortStart" => vec![skill::effects::SkillEffect::TakeFortStart],
        "TakeCastle" => cx
            .parsed("side")
            .map_or_default(|side| vec![skill::effects::SkillEffect::TakeCastle { side }]),
        "Flag" => vec![skill::effects::SkillEffect::PvpFlag],
        "CallLearnedSkill" => vec![skill::effects::SkillEffect::CallLearnedSkill {
            skill_id: cx.int_param("skillId", 0),
        }],
        "TriggerSkill" => {
            let Some(Ok(skill_id)) =
                value_at(params, "skillId", level).map(|v| v.trim().parse::<i32>())
            else {
                return Some(Vec::new());
            };
            let Some(target_type) = cx.target_type(TargetType::Target) else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkill {
                skill: (skill_id, cx.int_param("skillLevel", 1)),
                target_type,
                adjust_level: value_at(params, "adjustLevel", level)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        // A `skillLevel` of 0 means the caster's own learned level.
        "CallSkill" => match param("skillId") {
            Some(sid) if sid > 0.0 => {
                vec![skill::effects::SkillEffect::CallSkill {
                    skill_id: sid.to_i32(),
                    skill_level: param("skillLevel").unwrap_or(1.0).to_i32(),
                    skill_level_scale_to: param("skillLevelScaleTo").unwrap_or(0.0).to_i32(),
                    chance: param("chance").unwrap_or(100.0).to_i32(),
                }]
            }
            _ => Vec::new(),
        },
        _ => return None,
    })
}
