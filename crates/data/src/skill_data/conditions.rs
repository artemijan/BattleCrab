//! `<condition name>` → [`SkillCondition`]: the per-(level, sub-level) builder
//! for the skill conditions this port enforces.

use crate::model::skill::condition::{CompanionKind, ResidenceType, SkillCondition};

use super::finalize::apply_ranged_rows;
use super::{LeveledValues, ParsedCondition, value_at};

/// `<condition name="X">` → [`SkillCondition`] for one (level, sub) — the
/// counterpart of the effect match, and the single place a condition name
/// becomes enforceable (PLAN_G34_SKILL_PARITY.md §S1).
///
/// Returns `None` for a name this port doesn't implement. That is the
/// **fail-open** path Java has no equivalent of: the condition simply isn't
/// enforced and the skill casts where Java would refuse it. Every `None` is
/// already recorded by [`SkillGaps::conditions`](super::SkillGaps::conditions) at parse time, so the census
/// test names it — do not add a name here without also striking it off there.
pub(crate) fn build_condition(c: &ParsedCondition, level: i32, sub: i32) -> Option<SkillCondition> {
    use crate::model::skill::{AffectType, MountKind, PercentType, Vital};

    // Ranged rows (`RemainHpPer`'s `fromLevel`/`fromSubLevel` amounts) are
    // resolved the same way effect params are.
    let params = patched_condition_params(c, level, sub);
    let num = |key: &str| -> Option<i32> {
        value_at(&params, key, level).and_then(|v| v.parse::<f64>().ok().map(|f| f as i32))
    };
    let flag = |key: &str, default: bool| -> bool {
        value_at(&params, key, level).map_or(default, |v| v.eq_ignore_ascii_case("true"))
    };
    let percent =
        || value_at(&params, "percentType", level).map_or(PercentType::More, PercentType::from_xml);
    let affect =
        || value_at(&params, "affectType", level).map_or(AffectType::Caster, AffectType::from_xml);
    let weapon_mask = || {
        c.lists.get("weaponType").map_or(0, |types| {
            types.iter().fold(0u32, |acc, t| {
                acc | crate::item_data::kinds::WeaponType::from_name(t).mask_bit()
            })
        })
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
        // `Creature.getRace()` — the NPC template race for a monster, the
        // character race for a player. An unknown name would silently match
        // nothing, so a bad value drops the condition instead.
        "TargetRace" => value_at(&params, "race", level)
            .and_then(crate::enums::Race::from_name)
            .map(|race| SkillCondition::TargetRace { race }),
        "TargetMyParty" => Some(SkillCondition::TargetMyParty {
            include_me: flag("includeMe", false),
        }),
        "ConsumeBody" => Some(SkillCondition::ConsumeBody),
        "OpCanEscape" => Some(SkillCondition::CanEscape),
        "OpResurrection" => Some(SkillCondition::Resurrection),
        "OpUnlock" => Some(SkillCondition::Unlock),
        "OpTargetPc" => Some(SkillCondition::TargetPc),
        "OpCallPc" => Some(SkillCondition::CallPc),
        // Java `params.getInt("transformId", -1)`.
        "CanTransform" => Some(SkillCondition::CanTransform {
            transform_id: num("transformId").unwrap_or(-1),
        }),
        "CanUntransform" => Some(SkillCondition::CanUntransform),
        "CanSummon" => Some(SkillCondition::CanSummon),
        "CanSummonPet" => Some(SkillCondition::CanSummonPet),
        "OpMainjob" => Some(SkillCondition::OpMainjob),
        "CannotUseInTransform" => Some(SkillCondition::CannotUseInTransform {
            // Java `params.getInt("transformId", 0)`: 0 means "any
            // transformation", a positive id means that one only.
            transform_id: num("transformId").unwrap_or(0),
        }),
        "OpPledge" => Some(SkillCondition::OpPledge {
            level: num("level").unwrap_or(0),
        }),
        "OpCheckResidence" => Some(SkillCondition::OpCheckResidence {
            residence_ids: c
                .lists
                .get("residenceIds")
                .map(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect())
                .unwrap_or_default(),
            is_within: flag("isWithin", false),
        }),
        "CanSummonCubic" => Some(SkillCondition::CanSummonCubic),
        "CanSummonSiegeGolem" => Some(SkillCondition::CanSummonSiegeGolem),
        // Three Java classes, one body.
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
        // The symbol/totem gate. Before G34 S1 this had its **own** field on
        // `Skill` and its own inline check in `cast.rs`; it now goes through the
        // generic parse like every other condition, so there is one
        // representation instead of two that could drift.
        "OpExistNpc" => Some(SkillCondition::ExistNpc(
            crate::model::skill::condition::OpExistNpcCondition {
                npc_ids: c
                    .lists
                    .get("npcIds")
                    .map(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect())
                    .unwrap_or_default(),
                range: num("range").unwrap_or(0),
                is_around: flag("isAround", false),
            },
        )),
        "CheckSex" => Some(SkillCondition::CheckSex {
            // Java `params.getBoolean("isFemale")`.
            is_female: flag("isFemale", false),
        }),
        // An unrecognised `type`/`alignment` drops the whole condition rather
        // than guessing a default: a residence gate that silently passes is
        // worse than one the census still reports as missing.
        "OpHome" => value_at(&params, "type", level)
            .and_then(|v| match v {
                "CASTLE" => Some(ResidenceType::Castle),
                "CLANHALL" => Some(ResidenceType::ClanHall),
                "FORTRESS" => Some(ResidenceType::Fortress),
                _ => None,
            })
            .map(|residence| SkillCondition::Home { residence }),
        "OpTargetDoor" => Some(SkillCondition::TargetDoor {
            door_ids: id_list(c, "doorIds"),
        }),
        "OpTargetNpc" => Some(SkillCondition::TargetNpc {
            npc_ids: id_list(c, "npcIds"),
        }),
        "OpCompanion" => value_at(&params, "type", level)
            .and_then(|v| match v {
                "PET" => Some(CompanionKind::Pet),
                "MY_SUMMON" => Some(CompanionKind::MySummon),
                _ => None,
            })
            .map(|kind| SkillCondition::Companion { kind }),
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
        // `OpCheckAccountType` is `return false`.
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
        // ---- world state --------------------------------------------------
        "OpCheckAbnormal" => {
            value_at(&params, "type", level).map(|t| SkillCondition::CheckAbnormal {
                abnormal_type: t.to_string(),
                level: num("level").unwrap_or(0),
                has_abnormal: flag("hasAbnormal", false),
                // Java: `getEnum("affectType", …, SkillConditionAffectType.TARGET)`.
                affect: value_at(&params, "affectType", level)
                    .map_or(AffectType::Target, AffectType::from_xml),
            })
        }
        "OpCheckClass" => Some(SkillCondition::CheckClass {
            class_id: value_at(&params, "classId", level)
                .and_then(crate::model::class_names::class_id_by_name),
            affect: affect(),
            is_within: flag("isWithin", false),
        }),
        "OpCheckClassList" => Some(SkillCondition::CheckClassList {
            class_ids: c
                .lists
                .get("classIds")
                .map(|names| {
                    names
                        .iter()
                        .filter_map(|n| crate::model::class_names::class_id_by_name(n))
                        .collect()
                })
                .unwrap_or_default(),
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
        // `direction`: BACK → 0°, FRONT → 180°, anything else → -1° (the
        // course is added to `π + heading`, so 0° is behind the caster). Java
        // pads the range by 15 (`params.getInt("range") + 15`).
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
        // Java reads the `itemIds` list and, failing that, a lone `itemId`.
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
            mask: c.lists.get("armorType").map_or(0, |types| {
                types.iter().fold(0u8, |acc, t| {
                    acc | crate::item_data::kinds::ArmorType::from_name(t).mask_bit()
                })
            }),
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

/// A condition's `<xxxIds>` child list as ids — the shape `OpTargetDoor`,
/// `OpTargetNpc` and `OpExistNpc` all use. Unparseable entries are skipped
/// rather than zeroed, since id `0` would match nothing anyway.
fn id_list(c: &ParsedCondition, key: &str) -> Vec<i32> {
    c.lists
        .get(key)
        .map(|ids| ids.iter().filter_map(|v| v.parse().ok()).collect())
        .unwrap_or_default()
}

/// `finalize::patched_effects` for one condition: resolve its ranged `<value>` rows
/// into the level table before reading params off it.
fn patched_condition_params(c: &ParsedCondition, level: i32, sub: i32) -> LeveledValues {
    if c.sub_params.is_empty() {
        return c.params.clone();
    }
    let mut out = c.params.clone();
    apply_ranged_rows(&mut out, &c.sub_params, level, sub);
    out
}
