//! `<condition name="…">` → [`SkillCondition`]: one made-up condition per row.

use super::{named_xml, parse};
use crate::enums::Race;
use crate::model::skill::condition::{
    CompanionKind, OpExistNpcCondition, ResidenceType, SkillCondition as C,
};
use crate::model::skill::{AffectType, MountKind, PercentType, Vital};

/// Every parameter a condition reads, with Java's defaults where it is left
/// out.
#[test]
fn conditions_build_from_their_params() {
    use AffectType::{Both, Caster, Target};
    #[rustfmt::skip]
    let rows = [
        // SWORD 1 | BOW 8, HEAVY 4 | LIGHT 2: the masks of the worn kinds.
        ("EquipWeapon", "weaponType=<item>SWORD</item><item>BOW</item>", C::EquipWeapon { mask: 9 }),
        ("Op1hWeapon", "weaponType=<item>SWORD</item>", C::HandedWeapon { mask: 1, two_handed: false }),
        ("Op2hWeapon", "weaponType=<item>SWORD</item>", C::HandedWeapon { mask: 1, two_handed: true }),
        ("EquipArmor", "armorType=<item>HEAVY</item><item>LIGHT</item>", C::EquipArmor { mask: 6 }),
        ("OpEncumbered", "weightPercent=20 slotsPercent=10", C::Encumbered { weight_percent: 20, slots_percent: 10 }),
        ("RemainHpPer", "amount=60", C::RemainVital { vital: Vital::Hp, amount: 60, percent: PercentType::More, affect: Caster }),
        ("RemainHpPer", "amount=60 percentType=LESS affectType=TARGET", C::RemainVital { vital: Vital::Hp, amount: 60, percent: PercentType::Less, affect: Target }),
        ("RemainMpPer", "amount=60 affectType=BOTH", C::RemainVital { vital: Vital::Mp, amount: 60, percent: PercentType::More, affect: Both }),
        ("RemainCpPer", "amount=60", C::RemainVital { vital: Vital::Cp, amount: 60, percent: PercentType::More, affect: Caster }),
        ("EnergySaved", "amount=3", C::EnergySaved { amount: 3 }),
        ("OpEnergyMax", "amount=8", C::EnergyMax { amount: 8 }),
        ("SoulSaved", "amount=5", C::SoulSaved { amount: 5 }),
        ("CanBookmarkAddSlot", "teleportBookmarkSlots=3", C::CanBookmarkAddSlot { slots: 3 }),
        ("TargetRace", "race=UNDEAD", C::TargetRace { race: Race::Undead }),
        ("TargetMyParty", "", C::TargetMyParty { include_me: false }),
        ("TargetMyParty", "includeMe=true", C::TargetMyParty { include_me: true }),
        // The two "no id" defaults differ: 0 is "any transformation".
        ("CanTransform", "", C::CanTransform { transform_id: -1 }),
        ("CannotUseInTransform", "", C::CannotUseInTransform { transform_id: 0 }),
        ("CannotUseInTransform", "transformId=301", C::CannotUseInTransform { transform_id: 301 }),
        ("OpPledge", "level=5", C::OpPledge { level: 5 }),
        ("OpSocialClass", "", C::SocialClass { social_class: -1 }),
        ("OpCheckResidence", "residenceIds=<item>81</item><item>82</item> isWithin=true", C::OpCheckResidence { residence_ids: vec![81, 82], is_within: true }),
        ("OpInSiege", "residenceIds=<item>1</item>", C::InSiege { residence_ids: vec![1] }),
        // Three names, one check.
        ("CanUseInBattlefield", "", C::InsideSiegeZone),
        ("OpSiegeHammer", "", C::InsideSiegeZone),
        ("CanUseSwoopCannon", "", C::InsideSiegeZone),
        ("OpSkillAcquire", "skillId=5 hasLearned=true", C::SkillAcquire { skill_id: 5, has_learned: true }),
        ("OpSkill", "skillId=5", C::SkillKnown { skill_id: 5, skill_level: 1, has_learned: false }),
        ("OpStrider", "", C::Mounted { kind: MountKind::Strider }),
        ("OpWyvern", "", C::Mounted { kind: MountKind::Wyvern }),
        ("CheckLevel", "minLevel=40", C::CheckLevel { min: 40, max: i32::MAX, affect: Caster }),
        ("CheckLevel", "maxLevel=39 affectType=TARGET", C::CheckLevel { min: i32::MIN, max: 39, affect: Target }),
        ("CheckSex", "isFemale=true", C::CheckSex { is_female: true }),
        ("OpExistNpc", "npcIds=<item>13018</item><item>13019</item> range=200 isAround=false", C::ExistNpc(OpExistNpcCondition { npc_ids: vec![13018, 13019], range: 200, is_around: false })),
        ("OpHome", "type=CASTLE", C::Home { residence: ResidenceType::Castle }),
        ("OpHome", "type=CLANHALL", C::Home { residence: ResidenceType::ClanHall }),
        ("OpHome", "type=FORTRESS", C::Home { residence: ResidenceType::Fortress }),
        ("OpTargetDoor", "doorIds=<item>5</item>", C::TargetDoor { door_ids: vec![5] }),
        ("OpTargetNpc", "npcIds=<item>5</item>", C::TargetNpc { npc_ids: vec![5] }),
        ("OpNeedSummonOrPet", "npcIds=<item>5</item>", C::NeedSummonOrPet { npc_ids: vec![5] }),
        ("OpHaveSummonedNpc", "npcId=5", C::HaveSummonedNpc { npc_id: 5 }),
        ("OpCompanion", "type=PET", C::Companion { kind: CompanionKind::Pet }),
        ("OpCompanion", "type=MY_SUMMON", C::Companion { kind: CompanionKind::MySummon }),
        ("OpAlignment", "alignment=CHAOTIC", C::Alignment { affect: Caster, chaotic: true }),
        ("OpAlignment", "alignment=LAWFUL affectType=TARGET", C::Alignment { affect: Target, chaotic: false }),
        ("OpPkcount", "affectType=TARGET", C::PkCount { affect: Target }),
        ("OpInstantzone", "instanceId=9", C::Instantzone { instance_id: 9 }),
        // Its `affectType` defaults to the target, unlike every other one.
        ("OpCheckAbnormal", "type=STUN", C::CheckAbnormal { abnormal_type: "STUN".to_string(), level: 0, has_abnormal: false, affect: Target }),
        ("OpCheckAbnormal", "type=STUN level=2 hasAbnormal=true affectType=CASTER", C::CheckAbnormal { abnormal_type: "STUN".to_string(), level: 2, has_abnormal: true, affect: Caster }),
        ("OpCheckClass", "classId=WARRIOR", C::CheckClass { class_id: Some(1), affect: Caster, is_within: false }),
        ("OpCheckClassList", "classIds=<item>FIGHTER</item><item>MAGE</item> isWithin=true", C::CheckClassList { class_ids: vec![0, 10], affect: Caster, is_within: true }),
        ("OpCheckSkillList", "skillIds=<item>5</item><item>6</item> affectType=TARGET", C::CheckSkillList { skill_ids: vec![5, 6], affect: Target }),
        ("OpCheckSkill", "skillId=5", C::CheckSkillList { skill_ids: vec![5], affect: Caster }),
        ("OpCheckCastRange", "distance=200", C::CheckCastRange { distance: 200 }),
        // The course is added to the reversed heading; Java pads the range by 15.
        ("OpBlink", "direction=BACK range=400", C::Blink { angle: 0, range: 415 }),
        ("OpBlink", "direction=FRONT range=500", C::Blink { angle: 180, range: 515 }),
        ("OpBlink", "range=500", C::Blink { angle: -1, range: 515 }),
        ("OpEquipItem", "itemIds=<item>5</item><item>6</item> itemId=7", C::EquipItem { item_ids: vec![5, 6], affect: Caster }),
        ("OpEquipItem", "itemId=7", C::EquipItem { item_ids: vec![7], affect: Caster }),
        ("OpAffectedBySkill", "skillId=5 skillLevel=2", C::AffectedBySkill { skill_id: 5, skill_level: 2 }),
        ("OpNotAffectedBySkill", "skillId=5", C::NotAffectedBySkill { skill_id: 5, skill_level: -1 }),
        ("OpPeacezone", "", C::PeaceZone { inside: true }),
        ("OpNotInPeacezone", "", C::PeaceZone { inside: false }),
        ("CanSummonMulti", "summonPoints=2", C::CanSummonMulti { summon_points: 2 }),
        ("EquippedCloakEnchant", "amount=7", C::EquippedCloakEnchant { amount: 7 }),
        ("CanUseVitalityIncreaseItem", "amount=900", C::VitalityRoom { amount: 900 }),
        ("CanRefuelAirship", "amount=100", C::CanRefuelAirship { amount: 100 }),
        // Java's `return true; // TODO` and its one `return false`.
        ("OpAgathionEnergy", "", C::Constant { passes: true }),
        ("OpCheckAccountType", "", C::Constant { passes: false }),
    ];
    for (name, params, want) in rows {
        assert_eq!(
            build(name, params),
            (vec![want], false),
            "{name} [{params}]"
        );
    }
}

/// What the parser builds from one `<condition>`, and whether it recorded the
/// name as dropped.
fn build(name: &str, params: &str) -> (Vec<C>, bool) {
    let condition = named_xml("condition", name, params);
    let sd = parse(&format!(
        r#"<skill id="1" toLevel="1" name="T"><conditions>{condition}</conditions></skill>"#
    ));
    let conditions = sd.get(1, 1).expect("the skill").conditions.clone();
    let dropped = sd
        .gaps()
        .conditions
        .contains_key(&format!("conditions/{name}"));
    (conditions, dropped)
}

/// The conditions with nothing to read.
#[test]
fn param_less_conditions_build() {
    #[rustfmt::skip]
    let rows = [
        ("EquipShield", C::EquipShield),
        ("EquipSigil", C::EquipSigil),
        ("ConsumeBody", C::ConsumeBody),
        ("OpCanEscape", C::CanEscape),
        ("OpResurrection", C::Resurrection),
        ("OpUnlock", C::Unlock),
        ("OpTargetPc", C::TargetPc),
        ("OpCallPc", C::CallPc),
        ("CanUntransform", C::CanUntransform),
        ("CanSummon", C::CanSummon),
        ("CanSummonPet", C::CanSummonPet),
        ("CanSummonCubic", C::CanSummonCubic),
        ("CanSummonSiegeGolem", C::CanSummonSiegeGolem),
        ("OpMainjob", C::OpMainjob),
        ("OpSubjob", C::Subjob),
        ("BuildCamp", C::BuildCamp),
        ("PossessHolything", C::PossessHolything),
        ("OpCheckFlag", C::CheckFlag),
        ("NotInUnderwater", C::NotInUnderwater),
        ("OpNeedAgathion", C::OpNeedAgathion),
        ("OpSweeper", C::OpSweeper),
        ("TargetMyMentee", C::TargetMyMentee),
        ("TargetMyPledge", C::TargetMyPledge),
        ("OpNotInstantzone", C::NotInstantzone),
        ("OpSoulMax", C::SoulMax),
        ("OpCanNotUseAirship", C::NotOnAirShip),
        ("OpNotOlympiad", C::NotOlympiad),
        ("OpNotCursed", C::NotCursed),
        ("OpCannotUseTargetWithPrivateStore", C::TargetNoPrivateStore),
        ("OpHaveSummon", C::HaveSummon),
        ("OpCheckCrtEffect", C::CheckCrtEffect),
        ("OpChangeWeapon", C::ChangeWeapon),
    ];
    for (name, want) in rows {
        assert_eq!(build(name, ""), (vec![want], false), "{name}");
    }
}

/// A condition that cannot be read is dropped and recorded rather than guessed:
/// a gate that silently passes is worse than one the report names.
#[test]
fn an_unreadable_condition_is_recorded() {
    for (name, params) in [
        ("MoonPhase", ""),
        ("TargetRace", "race=MOON"),
        ("OpHome", "type=MOON"),
        ("OpCompanion", ""),
        ("OpAlignment", "alignment=NEUTRAL"),
        ("OpSkillAcquire", ""),
        ("OpSkill", ""),
        ("OpCheckAbnormal", ""),
        ("OpCheckSkill", ""),
        ("OpCheckCastRange", ""),
        ("OpBlink", "direction=BACK"),
        ("OpHaveSummonedNpc", ""),
    ] {
        assert_eq!(build(name, params), (vec![], true), "{name} [{params}]");
    }
}

/// Java keeps one list per `SkillConditionScope`.
#[test]
fn conditions_are_filed_by_their_block() {
    let sd = parse(
        r#"<skill id="1" toLevel="1" name="T">
            <conditions><condition name="CanSummon" /></conditions>
            <targetConditions><condition name="ConsumeBody" /></targetConditions>
            <passiveConditions>
                <condition name="EquipWeapon"><weaponType><item>BOW</item></weaponType></condition>
            </passiveConditions>
        </skill>"#,
    );
    let s = sd.get(1, 1).expect("the skill");
    assert_eq!(s.conditions, [C::CanSummon]);
    assert_eq!(s.target_conditions, [C::ConsumeBody]);
    assert_eq!(s.passive_conditions, [C::EquipWeapon { mask: 8 }]);
}
