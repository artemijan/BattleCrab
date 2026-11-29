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
        // `FORTRESS` has no arm on purpose — with no fortress
        // system it would be a destination that cannot be
        // resolved, and letting it drop keeps it visible in the
        // census instead of silently teleporting to town.
        "Escape"
            if matches!(
                value_at(params, "escapeType", level),
                Some("TOWN" | "CLANHALL" | "CASTLE")
            ) =>
        {
            vec![skill::effects::SkillEffect::Escape {
                dest: match value_at(params, "escapeType", level) {
                    Some("CLANHALL") => skill::effects::EscapeDest::ClanHall,
                    Some("CASTLE") => skill::effects::EscapeDest::Castle,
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
        "TeleportToTeleportLocation" => {
            vec![skill::effects::SkillEffect::TeleportToTeleportLocation]
        }
        // Java's required `amount`: a missing one drops the effect.
        "ModifyCraftPoints" => param("amount")
            .map(|amount| skill::effects::SkillEffect::ModifyCraftPoints {
                amount: amount as i32,
            })
            .into_iter()
            .collect(),
        "ModifyMagicLampPoints" => vec![skill::effects::SkillEffect::ModifyMagicLampPoints {
            amount: param("amount").unwrap_or(0.0) as i32,
        }],
        "VipUp" => vec![skill::effects::SkillEffect::VipUp {
            amount: param("amount").unwrap_or(0.0) as i64,
        }],
        "GiveSp" => vec![skill::effects::SkillEffect::GiveSp {
            sp: param("sp").unwrap_or(0.0) as i64,
        }],
        "GiveExpAndSp" => vec![skill::effects::SkillEffect::GiveExpAndSp {
            xp: cx.int_param("xp", 0),
            sp: cx.int_param("sp", 0),
        }],
        "GiveXp" => vec![skill::effects::SkillEffect::GiveXp {
            xp: param("xp").unwrap_or(0.0) as i64,
            level: cx.int_param("level", 0),
            percentage: param("percentage").unwrap_or(0.0),
        }],
        "GivePetXp" => vec![skill::effects::SkillEffect::GivePetXp {
            xp: cx.int_param("xp", 0),
        }],
        "GiveClanReputation" => vec![skill::effects::SkillEffect::GiveClanReputation {
            reputation: cx.int_param("reputation", 0),
        }],
        "PkCount" => vec![skill::effects::SkillEffect::PkCount {
            amount: cx.int_param("amount", 0),
        }],
        "VitalityPointUp" => vec![skill::effects::SkillEffect::VitalityPointUp {
            value: cx.int_param("value", 0),
        }],
        "SayhaGraceSupport" => vec![skill::effects::SkillEffect::SayhaGraceSupport],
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
        "AddHuntingTime" => vec![skill::effects::SkillEffect::AddHuntingTime {
            zone_id: param("zoneId").unwrap_or(0.0) as i32,
            time: param("time").unwrap_or(3_600_000.0) as i64,
        }],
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
        "TakeCastle" => value_at(params, "side", level)
            .and_then(crate::model::castle::CastleSide::from_string)
            .map(|side| vec![skill::effects::SkillEffect::TakeCastle { side }])
            .unwrap_or_default(),
        "TakeFortStart" => vec![skill::effects::SkillEffect::TakeFortStart],
        "TakeCastleStart" => vec![skill::effects::SkillEffect::TakeCastleStart],
        "TakeFort" => vec![skill::effects::SkillEffect::TakeFort],
        "Flag" => vec![skill::effects::SkillEffect::PvpFlag],
        // `CallRandomSkill.java` — `id,level;id,level`. A bad number
        // throws in Java, and an empty list throws at cast time
        // (`Rnd.get(0)` then `get(0)`): both drop the effect here.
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
            .map(|skills| vec![skill::effects::SkillEffect::CallRandomSkill { skills }])
            .unwrap_or_default(),
        // `CallSkill.java` — `skillLevel` defaults to 1 and a declared 0
        // means "the effector's own learned level"; `skillLevelScaleTo`
        // defaults to 0 (off).
        "CallSkill" => match param("skillId") {
            Some(sid) if sid > 0.0 => {
                // The id lists are `,`-separated; a bad id throws in Java.
                let ids = |key: &str| -> Option<Vec<i32>> {
                    value_at(params, key, level)
                        .unwrap_or("")
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.trim().parse().ok())
                        .collect()
                };
                let (Some(target_check_skill_ids), Some(affected_by), Some(not_affected_by)) = (
                    ids("targetCheckSkillId"),
                    ids("isAffectedBySkillId"),
                    ids("isNotAffectedBySkillId"),
                ) else {
                    return Some(Vec::new());
                };
                vec![skill::effects::SkillEffect::CallSkill {
                    skill_id: sid as i32,
                    skill_level: param("skillLevel").unwrap_or(1.0) as i32,
                    skill_sub_level: cx.int_param("skillSubLevel", 0),
                    skill_level_scale_to: param("skillLevelScaleTo").unwrap_or(0.0) as i32,
                    chance: param("chance").unwrap_or(100.0) as i32,
                    checks: skill::effects::CallSkillChecks {
                        abnormal_type: value_at(params, "checkAbnormalType", level)
                            .map(str::to_string),
                        target_check_skill_ids,
                        target_check_skill_level: cx.int_param("targetCheckSkillLevel", 1),
                        affected_by,
                        not_affected_by,
                    },
                }]
            }
            _ => Vec::new(),
        },
        "CallSkillByEnemyRace" => {
            use crate::enums::Race;
            let skills = [
                ("humanSkillId", Race::Human),
                ("elfSkillId", Race::Elf),
                ("dElfSkillId", Race::DarkElf),
                ("dwarfSkillId", Race::Dwarf),
                ("orcSkillId", Race::Orc),
                ("kamaelSkillId", Race::Kamael),
                ("sylphSkillId", Race::Sylph),
                ("hElfSkillId", Race::HighElf),
            ]
            .into_iter()
            .map(|(key, race)| (race, cx.int_param(key, 0)))
            .filter(|&(_, id)| id > 0)
            .collect();
            vec![skill::effects::SkillEffect::CallSkillByEnemyRace {
                skills,
                skill_level: cx.int_param("skillLevel", 1),
            }]
        }
        // `CallSkillByKill.java` starts its kill listener in `onStart`, which
        // only a continuous effect runs; its one carrier, Assassination
        // (87307), is `A1`, whose `<effects>` never start, so it never fires.
        "CallSkillByKill" => Vec::new(),
        _ => return None,
    })
}
