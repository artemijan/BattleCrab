//! Effects with a world-side action rather than a stat or an abnormal:
//! teleports, doors, recipe books, appearance changes, clan messages.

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
        "Escape"
            if matches!(
                value_at(params, "escapeType", level),
                Some("TOWN" | "CLANHALL" | "CASTLE" | "FORTRESS")
            ) =>
        {
            vec![skill::effects::SkillEffect::Escape {
                dest: match value_at(params, "escapeType", level) {
                    Some("CLANHALL") => skill::effects::EscapeDest::ClanHall,
                    Some("CASTLE") => skill::effects::EscapeDest::Castle,
                    Some("FORTRESS") => skill::effects::EscapeDest::Fortress,
                    _ => skill::effects::EscapeDest::Town,
                },
            }]
        }
        // Fixed-destination teleports — the Scrolls of Escape.
        // Coordinates are per *level*: skill 2213 alone carries
        // 22 towns, one per level.
        "Teleport" => vec![skill::effects::SkillEffect::Teleport {
            x: param("x").unwrap_or(0.0) as i32,
            y: param("y").unwrap_or(0.0) as i32,
            z: param("z").unwrap_or(0.0) as i32,
        }],
        "TeleportToTarget" => vec![skill::effects::SkillEffect::TeleportToTarget],
        "EnableCloak" => vec![skill::effects::SkillEffect::EnableCloak],
        "IgnoreDeath" => vec![skill::effects::SkillEffect::IgnoreDeath],
        "ClassChange" => vec![skill::effects::SkillEffect::ClassChange {
            index: cx.int_param("index", 0),
        }],
        // Java's constructor reads `npcId` with no default: without one it
        // throws and `SkillData` drops the effect.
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
        // `params.getInt("radius")` has no default: a missing one throws.
        "FlyAway" => match value_at(params, "radius", level).and_then(|v| v.parse().ok()) {
            Some(radius) => vec![skill::effects::SkillEffect::FlyAway { radius }],
            None => Vec::new(),
        },
        "TeleportToSummon" => vec![skill::effects::SkillEffect::TeleportToSummon {
            max_distance: param("distance").unwrap_or(-1.0),
        }],
        "GiveSp" => vec![skill::effects::SkillEffect::GiveSp {
            sp: param("sp").unwrap_or(0.0) as i64,
        }],
        "PkCount" => vec![skill::effects::SkillEffect::PkCount {
            amount: param("amount").unwrap_or(0.0) as i32,
        }],
        // Java's constructor throws on a mode other than DIFF/RESET; the
        // effect is dropped instead.
        "KarmaCount" => match value_at(params, "mode", level).unwrap_or("DIFF") {
            mode @ ("DIFF" | "RESET") => vec![skill::effects::SkillEffect::KarmaCount {
                amount: param("amount").unwrap_or(0.0) as i32,
                reset: mode == "RESET",
            }],
            _ => vec![],
        },
        "GiveXp" => vec![skill::effects::SkillEffect::GiveXp {
            xp: param("xp").unwrap_or(0.0) as i64,
            level: param("level").unwrap_or(0.0) as i32,
            percentage: param("percentage").unwrap_or(0.0),
        }],
        "ReuseSkillById" => vec![skill::effects::SkillEffect::ReuseSkillById {
            skill_id: param("skillId").unwrap_or(0.0) as i32,
            amount: param("amount").unwrap_or(0.0) as i32,
        }],
        "RefuelAirship" => vec![skill::effects::SkillEffect::RefuelAirship {
            value: param("value").unwrap_or(0.0) as i32,
        }],
        "VitalityPointUp" => vec![skill::effects::SkillEffect::VitalityPointUp {
            value: param("value").unwrap_or(0.0) as i32,
        }],
        // `instanceId` is a `;` list; Java keeps it in a set.
        "ResetInstanceEntry" => {
            let mut instance_ids: Vec<i32> = value_at(params, "instanceId", level)
                .map(|v| {
                    v.split(';')
                        .filter_map(|id| id.trim().parse().ok())
                        .collect()
                })
                .unwrap_or_default();
            instance_ids.sort_unstable();
            instance_ids.dedup();
            vec![skill::effects::SkillEffect::ResetInstanceEntry { instance_ids }]
        }
        // Java throws if amount is 0/missing; we drop the effect
        // (silent no-op) to match how other bad effect bodies fall
        // through, rather than panicking at data-load.
        "GiveRecommendation" => match param("amount") {
            Some(amount) if amount != 0.0 => {
                vec![skill::effects::SkillEffect::GiveRecommendation {
                    amount: amount as i32,
                }]
            }
            _ => Vec::new(),
        },
        "SetSkill" => vec![skill::effects::SkillEffect::SetSkill {
            skill_id: cx.int_param("skillId", 0),
            // Java defaults this to 1, not 0.
            skill_level: cx.int_param("skillLevel", 1),
        }],
        // Java `params.getInt("sp", 0)` — an int on the XML, but
        // the award path takes the same i64 as every other SP
        // grant.
        // The three appearance potions, one variant.
        "ChangeFace" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::Face,
            value: param("value").unwrap_or(0.0) as i32,
        }],
        "ChangeHairStyle" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::HairStyle,
            value: param("value").unwrap_or(0.0) as i32,
        }],
        "ChangeHairColor" => vec![skill::effects::SkillEffect::ChangeAppearance {
            part: skill::effects::AppearancePart::HairColor,
            value: param("value").unwrap_or(0.0) as i32,
        }],
        "SendSystemMessageToClan" => {
            vec![skill::effects::SkillEffect::SendSystemMessageToClan {
                message_id: param("id").unwrap_or(0.0) as i16,
            }]
        }
        // Java's `chance` default is 0 — a door skill with no
        // `<chance>` never opens anything. Unlock declares one
        // at every level, so the default is only a guard.
        "OpenDoor" => vec![skill::effects::SkillEffect::OpenDoor {
            chance: param("chance").unwrap_or(0.0) as i32,
            is_item: value_at(params, "isItem", level) == Some("true"),
        }],
        "OpenChest" => vec![skill::effects::SkillEffect::OpenChest],
        // "Common Craft" (1322) / "Dwarven Craft" (1321): param-less
        // self-closing effects whose whole job is to open the recipe
        // window. Without these arms both skills parsed to zero
        // effects and the cast did nothing.
        "OpenCommonRecipeBook" => {
            vec![skill::effects::SkillEffect::OpenRecipeBook { dwarven: false }]
        }
        "OpenDwarfRecipeBook" => {
            vec![skill::effects::SkillEffect::OpenRecipeBook { dwarven: true }]
        }
        // Both the basic (247) and advanced (326) HQ skills
        // carry this; only 326 sets `<isAdvanced>true</…>`,
        // which halves the flag's incoming damage.
        "HeadquarterCreate" => {
            vec![skill::effects::SkillEffect::CreateHeadquarter {
                advanced: value_at(params, "isAdvanced", level)
                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            }]
        }
        // Java's `params.getEnum("side", CastleSide.class)` throws on a
        // missing or unknown side, so the effect is dropped rather than
        // defaulted.
        "TakeCastleStart" => vec![skill::effects::SkillEffect::TakeCastleStart],
        "TakeFort" => vec![skill::effects::SkillEffect::TakeFort],
        "TakeFortStart" => vec![skill::effects::SkillEffect::TakeFortStart],
        "TakeCastle" => value_at(params, "side", level)
            .and_then(crate::model::castle::CastleSide::from_string)
            .map(|side| vec![skill::effects::SkillEffect::TakeCastle { side }])
            .unwrap_or_default(),
        "Flag" => vec![skill::effects::SkillEffect::PvpFlag],
        "CallLearnedSkill" => vec![skill::effects::SkillEffect::CallLearnedSkill {
            skill_id: cx.int_param("skillId", 0),
        }],
        // `CallSkill.java` — `skillLevel` defaults to 1 and a declared 0
        // means "the effector's own learned level"; `skillLevelScaleTo`
        // defaults to 0 (off).
        // `TriggerSkill.java` — `skillId` has no default (a carrier without
        // one fails to construct), `skillLevel` defaults to 1, `targetType`
        // to `TARGET` (an unknown name throws).
        "TriggerSkill" => {
            let Some(Ok(skill_id)) =
                value_at(params, "skillId", level).map(|v| v.trim().parse::<i32>())
            else {
                return Some(Vec::new());
            };
            vec![skill::effects::SkillEffect::TriggerSkill {
                skill: (skill_id, cx.int_param("skillLevel", 1)),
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
        "CallSkill" => match param("skillId") {
            Some(sid) if sid > 0.0 => {
                vec![skill::effects::SkillEffect::CallSkill {
                    skill_id: sid as i32,
                    skill_level: param("skillLevel").unwrap_or(1.0) as i32,
                    skill_level_scale_to: param("skillLevelScaleTo").unwrap_or(0.0) as i32,
                    chance: param("chance").unwrap_or(100.0) as i32,
                }]
            }
            _ => Vec::new(),
        },
        _ => return None,
    })
}
