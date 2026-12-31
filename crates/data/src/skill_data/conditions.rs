use crate::model::skill::condition::SkillCondition;

use super::finalize::apply_ranged_rows;
use super::{LeveledValues, ParsedCondition, parsed_at, value_at};
use crate::item_data::kinds::{ArmorType, WeaponType};

/// `None` for a name not implemented: the condition is then not enforced, and
/// the parser records it as a gap.
pub(crate) fn build_condition(c: &ParsedCondition, level: i32, sub: i32) -> Option<SkillCondition> {
    use crate::model::skill::{AffectType, MountKind, PercentType, Vital};

    let params = patched_condition_params(c, level, sub);
    let num = |key: &str| -> Option<i32> {
        value_at(&params, key, level)
            .and_then(|v| v.parse::<f64>().ok().map(commons::number::ToNumber::to_i32))
    };
    let flag = |key: &str, default: bool| -> bool {
        value_at(&params, key, level).map_or(default, |v| v.eq_ignore_ascii_case("true"))
    };
    let percent = || parsed_at(&params, "percentType", level).unwrap_or(PercentType::More);
    let affect = || parsed_at(&params, "affectType", level).unwrap_or(AffectType::Caster);
    let weapon_mask = || {
        let types = c.lists.get("weaponType").into_iter().flatten();
        types
            .map(|t| t.parse::<WeaponType>().unwrap_or_default().mask_bit())
            .fold(0, |mask, bit| mask | bit)
    };
    let remain = |vital: Vital| {
        Some(SkillCondition::RemainVital {
            vital,
            amount: num("amount").unwrap_or(0),
            percent: percent(),
            affect: affect(),
        })
    };

    match c.name.as_str() {
        "EquipWeapon" => Some(SkillCondition::EquipWeapon {
            mask: weapon_mask(),
        }),
        "EquipShield" => Some(SkillCondition::EquipShield),
        "Op1hWeapon" => Some(SkillCondition::HandedWeapon {
            mask: weapon_mask(),
            two_handed: false,
        }),
        "Op2hWeapon" => Some(SkillCondition::HandedWeapon {
            mask: weapon_mask(),
            two_handed: true,
        }),
        "OpEncumbered" => Some(SkillCondition::Encumbered {
            weight_percent: num("weightPercent").unwrap_or(0),
            slots_percent: num("slotsPercent").unwrap_or(0),
        }),
        "RemainHpPer" => remain(Vital::Hp),
        "RemainMpPer" => remain(Vital::Mp),
        "RemainCpPer" => remain(Vital::Cp),
        "EnergySaved" => Some(SkillCondition::EnergySaved {
            amount: num("amount").unwrap_or(0),
        }),
        "OpEnergyMax" => Some(SkillCondition::EnergyMax {
            amount: num("amount").unwrap_or(0),
        }),
        "TargetRace" => {
            parsed_at(&params, "race", level).map(|race| SkillCondition::TargetRace { race })
        }
        "TargetMyParty" => Some(SkillCondition::TargetMyParty {
            include_me: flag("includeMe", false),
        }),
        "ConsumeBody" => Some(SkillCondition::ConsumeBody),
        "OpCanEscape" => Some(SkillCondition::CanEscape),
        "OpResurrection" => Some(SkillCondition::Resurrection),
        "OpUnlock" => Some(SkillCondition::Unlock),
        "OpTargetPc" => Some(SkillCondition::TargetPc),
        "OpCallPc" => Some(SkillCondition::CallPc),
        "CanTransform" => Some(SkillCondition::CanTransform {
            transform_id: num("transformId").unwrap_or(-1),
        }),
        "CanUntransform" => Some(SkillCondition::CanUntransform),
        "CanSummon" => Some(SkillCondition::CanSummon),
        "CanSummonPet" => Some(SkillCondition::CanSummonPet),
        "OpMainjob" => Some(SkillCondition::OpMainjob),
        "CannotUseInTransform" => Some(SkillCondition::CannotUseInTransform {
            // 0 means any transformation.
            transform_id: num("transformId").unwrap_or(0),
        }),
        "OpPledge" => Some(SkillCondition::OpPledge {
            level: num("level").unwrap_or(0),
        }),
        "OpCheckResidence" => Some(SkillCondition::OpCheckResidence {
            residence_ids: c
                .lists
                .get("residenceIds")
                .map_or_default(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect()),
            is_within: flag("isWithin", false),
        }),
        "CanSummonCubic" => Some(SkillCondition::CanSummonCubic),
        "CanSummonSiegeGolem" => Some(SkillCondition::CanSummonSiegeGolem),
        "CanUseInBattlefield" | "OpSiegeHammer" | "CanUseSwoopCannon" => {
            Some(SkillCondition::InsideSiegeZone)
        }
        "OpSocialClass" => Some(SkillCondition::SocialClass {
            social_class: num("socialClass").unwrap_or(-1),
        }),
        "BuildCamp" => Some(SkillCondition::BuildCamp),
        "PossessHolything" => Some(SkillCondition::PossessHolything),
        "OpCheckFlag" => Some(SkillCondition::CheckFlag),
        "OpSkillAcquire" => num("skillId").map(|skill_id| SkillCondition::SkillAcquire {
            skill_id,
            has_learned: flag("hasLearned", false),
        }),
        "OpStrider" => Some(SkillCondition::Mounted {
            kind: MountKind::Strider,
        }),
        "OpWyvern" => Some(SkillCondition::Mounted {
            kind: MountKind::Wyvern,
        }),
        "NotInUnderwater" => Some(SkillCondition::NotInUnderwater),
        "CheckLevel" => Some(SkillCondition::CheckLevel {
            min: num("minLevel").unwrap_or(i32::MIN),
            max: num("maxLevel").unwrap_or(i32::MAX),
            affect: affect(),
        }),
        "OpExistNpc" => Some(SkillCondition::ExistNpc(
            crate::model::skill::condition::OpExistNpcCondition {
                npc_ids: c
                    .lists
                    .get("npcIds")
                    .map_or_default(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect()),
                range: num("range").unwrap_or(0),
                is_around: flag("isAround", false),
            },
        )),
        "CheckSex" => Some(SkillCondition::CheckSex {
            is_female: flag("isFemale", false),
        }),
        "OpHome" => {
            parsed_at(&params, "type", level).map(|residence| SkillCondition::Home { residence })
        }
        "OpTargetDoor" => Some(SkillCondition::TargetDoor {
            door_ids: id_list(c, "doorIds"),
        }),
        "OpTargetNpc" => Some(SkillCondition::TargetNpc {
            npc_ids: id_list(c, "npcIds"),
        }),
        "OpCompanion" => {
            parsed_at(&params, "type", level).map(|kind| SkillCondition::Companion { kind })
        }
        "OpAlignment" => value_at(&params, "alignment", level)
            .and_then(|v| match v {
                "LAWFUL" => Some(false),
                "CHAOTIC" => Some(true),
                _ => None,
            })
            .map(|chaotic| SkillCondition::Alignment {
                affect: affect(),
                chaotic,
            }),
        // ---- answers that do not depend on the cast ----------------------
        // Java bodies that are `return true; // TODO`.
        "OpAgathionEnergy"
        | "CanEnchantAttribute"
        | "TargetItemCrystalType"
        | "OpEnchantRange"
        | "CanUseInDragonLair"
        | "OpUsePraseed"
        | "CanChangeVitalItemCount"
        | "BuildAdvanceBase" => Some(SkillCondition::Constant { passes: true }),
        "OpNeedAgathion" => Some(SkillCondition::OpNeedAgathion),
        "OpSweeper" => Some(SkillCondition::OpSweeper),
        "CanRefuelAirship" => Some(SkillCondition::CanRefuelAirship {
            amount: num("amount").unwrap_or(0),
        }),
        "TargetMyMentee" => Some(SkillCondition::TargetMyMentee),
        "OpCheckAccountType" => Some(SkillCondition::Constant { passes: false }),
        "OpInstantzone" => Some(SkillCondition::Instantzone {
            instance_id: num("instanceId").unwrap_or(0),
        }),
        "OpNotInstantzone" => Some(SkillCondition::NotInstantzone),
        "SoulSaved" => Some(SkillCondition::SoulSaved {
            amount: num("amount").unwrap_or(0),
        }),
        "OpSoulMax" => Some(SkillCondition::SoulMax),
        "CanBookmarkAddSlot" => Some(SkillCondition::CanBookmarkAddSlot {
            slots: num("teleportBookmarkSlots").unwrap_or(0),
        }),
        "OpCanNotUseAirship" => Some(SkillCondition::NotOnAirShip),
        "OpCheckAbnormal" => {
            value_at(&params, "type", level).map(|t| SkillCondition::CheckAbnormal {
                abnormal_type: t.to_string(),
                level: num("level").unwrap_or(0),
                has_abnormal: flag("hasAbnormal", false),
                affect: match value_at(&params, "affectType", level) {
                    None => AffectType::Target,
                    Some(name) => name.parse().unwrap_or_default(),
                },
            })
        }
        "OpCheckClass" => Some(SkillCondition::CheckClass {
            class_id: value_at(&params, "classId", level)
                .and_then(crate::model::class_names::class_id_by_name),
            affect: affect(),
            is_within: flag("isWithin", false),
        }),
        "OpCheckClassList" => Some(SkillCondition::CheckClassList {
            class_ids: c.lists.get("classIds").map_or_default(|names| {
                names
                    .iter()
                    .filter_map(|n| crate::model::class_names::class_id_by_name(n))
                    .collect()
            }),
            affect: affect(),
            is_within: flag("isWithin", false),
        }),
        "OpCheckSkillList" => Some(SkillCondition::CheckSkillList {
            skill_ids: id_list(c, "skillIds"),
            affect: affect(),
        }),
        "OpCheckSkill" => num("skillId").map(|id| SkillCondition::CheckSkillList {
            skill_ids: vec![id],
            affect: affect(),
        }),
        "OpCheckCastRange" => {
            num("distance").map(|distance| SkillCondition::CheckCastRange { distance })
        }
        // Degrees: 0 is behind the caster, 180 in front, -1 for anything else.
        // The range is padded by 15.
        "OpBlink" => num("range").map(|range| SkillCondition::Blink {
            angle: match value_at(&params, "direction", level) {
                Some("BACK") => 0,
                Some("FRONT") => 180,
                _ => -1,
            },
            range: range + 15,
        }),
        "OpNotOlympiad" => Some(SkillCondition::NotOlympiad),
        "OpNotCursed" => Some(SkillCondition::NotCursed),
        "OpPkcount" => Some(SkillCondition::PkCount { affect: affect() }),
        "TargetMyPledge" => Some(SkillCondition::TargetMyPledge),
        "OpPeacezone" => Some(SkillCondition::PeaceZone { inside: true }),
        "OpNotInPeacezone" => Some(SkillCondition::PeaceZone { inside: false }),
        "OpEquipItem" => Some(SkillCondition::EquipItem {
            item_ids: match id_list(c, "itemIds") {
                ids if ids.is_empty() => num("itemId").into_iter().collect(),
                ids => ids,
            },
            affect: affect(),
        }),
        "OpCannotUseTargetWithPrivateStore" => Some(SkillCondition::TargetNoPrivateStore),
        "OpHaveSummon" => Some(SkillCondition::HaveSummon),
        "OpNeedSummonOrPet" => Some(SkillCondition::NeedSummonOrPet {
            npc_ids: id_list(c, "npcIds"),
        }),
        "OpHaveSummonedNpc" => {
            num("npcId").map(|npc_id| SkillCondition::HaveSummonedNpc { npc_id })
        }
        "OpSubjob" => Some(SkillCondition::Subjob),
        "OpAffectedBySkill" => Some(SkillCondition::AffectedBySkill {
            skill_id: num("skillId").unwrap_or(-1),
            skill_level: num("skillLevel").unwrap_or(-1),
        }),
        "OpNotAffectedBySkill" => Some(SkillCondition::NotAffectedBySkill {
            skill_id: num("skillId").unwrap_or(-1),
            skill_level: num("skillLevel").unwrap_or(-1),
        }),
        "OpCheckCrtEffect" => Some(SkillCondition::CheckCrtEffect),
        "OpInSiege" => Some(SkillCondition::InSiege {
            residence_ids: id_list(c, "residenceIds"),
        }),
        "EquipArmor" => Some(SkillCondition::EquipArmor {
            mask: c
                .lists
                .get("armorType")
                .into_iter()
                .flatten()
                .map(|t| t.parse::<ArmorType>().unwrap_or_default().mask_bit())
                .fold(0, |mask, bit| mask | bit),
        }),
        "EquipSigil" => Some(SkillCondition::EquipSigil),
        "EquippedCloakEnchant" => Some(SkillCondition::EquippedCloakEnchant {
            amount: num("amount").unwrap_or(0),
        }),
        "OpChangeWeapon" => Some(SkillCondition::ChangeWeapon),
        "CanSummonMulti" => Some(SkillCondition::CanSummonMulti {
            summon_points: num("summonPoints").unwrap_or(0),
        }),
        "CanUseVitalityIncreaseItem" => Some(SkillCondition::VitalityRoom {
            amount: num("amount").unwrap_or(0),
        }),
        "OpSkill" => num("skillId").map(|skill_id| SkillCondition::SkillKnown {
            skill_id,
            skill_level: num("skillLevel").unwrap_or(1),
            has_learned: flag("hasLearned", false),
        }),
        _ => None,
    }
}

fn id_list(c: &ParsedCondition, key: &str) -> Vec<i32> {
    c.lists
        .get(key)
        .map_or_default(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect())
}

fn patched_condition_params(c: &ParsedCondition, level: i32, sub: i32) -> LeveledValues {
    if c.sub_params.is_empty() {
        return c.params.clone();
    }
    let mut out = c.params.clone();
    apply_ranged_rows(&mut out, &c.sub_params, level, sub);
    out
}
