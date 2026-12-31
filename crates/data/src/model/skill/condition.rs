use super::{AffectType, MountKind, PercentType, Vital};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SkillCondition {
    EquipWeapon {
        mask: u32,
    },
    EquipShield,
    CanUntransform,
    /// The weapon must also fill both hands (`two_handed`) or not.
    HandedWeapon {
        mask: u32,
        two_handed: bool,
    },
    /// Free inventory slots and free weight, in percent, must both be at least
    /// the declared amounts; quest items do not count.
    Encumbered {
        weight_percent: i32,
        slots_percent: i32,
    },
    RemainVital {
        vital: Vital,
        amount: i32,
        percent: PercentType,
        affect: AffectType,
    },
    EnergySaved {
        amount: i32,
    },
    EnergyMax {
        amount: i32,
    },
    CanBookmarkAddSlot {
        slots: i32,
    },
    SoulSaved {
        amount: i32,
    },
    SoulMax,
    TargetRace {
        race: crate::enums::Race,
    },
    TargetMyParty {
        include_me: bool,
    },
    ConsumeBody,
    CanEscape,
    Resurrection,
    Unlock,
    TargetPc,
    CallPc,
    /// `transform_id` is -1 when absent. Flying forms are refused east of
    /// `GRACIA_MAX_X`.
    CanTransform {
        transform_id: i32,
    },
    CanSummonPet,
    OpMainjob,
    /// With a `transform_id`, refused only while wearing that transformation.
    CannotUseInTransform {
        transform_id: i32,
    },
    OpPledge {
        level: i32,
    },
    OpCheckResidence {
        residence_ids: Vec<i32>,
        is_within: bool,
    },
    CanSummon,
    CanSummonCubic,
    OpSweeper,
    OpNeedAgathion,
    TargetMyMentee,
    CanSummonSiegeGolem,
    InsideSiegeZone,
    /// -1 = clan leader only; the leader always passes.
    SocialClass {
        social_class: i32,
    },
    BuildCamp,
    PossessHolything,
    CheckFlag,
    SkillAcquire {
        skill_id: i32,
        has_learned: bool,
    },
    Mounted {
        kind: MountKind,
    },
    NotInUnderwater,
    CheckLevel {
        min: i32,
        max: i32,
        affect: AffectType,
    },
    CheckSex {
        is_female: bool,
    },
    ExistNpc(OpExistNpcCondition),
    Home {
        residence: ResidenceType,
    },
    TargetDoor {
        door_ids: Vec<i32>,
    },
    /// For a player caster the current selection counts, not the resolved
    /// target (they differ for `SELF` skills).
    TargetNpc {
        npc_ids: Vec<i32>,
    },
    Companion {
        kind: CompanionKind,
    },
    /// Chaotic is reputation < 0; lawful includes 0.
    Alignment {
        affect: AffectType,
        chaotic: bool,
    },
    /// Asks the caster, not the target. The negative form means "not at that
    /// level", not "does not know it".
    SkillKnown {
        skill_id: i32,
        skill_level: i32,
        has_learned: bool,
    },
    /// A handler whose answer does not depend on the cast: the Java classes
    /// that are literally `return true; // TODO` (or `return false`). The
    /// builder says which, per name.
    Constant {
        passes: bool,
    },
    Instantzone {
        instance_id: i32,
    },
    NotInstantzone,
    NotOnAirShip,
    /// The abnormal counts at `level` or better; the affected side defaults to
    /// the target.
    CheckAbnormal {
        abnormal_type: String,
        level: i32,
        has_abnormal: bool,
        affect: AffectType,
    },
    /// `None` is an unknown class name, which no one is. The `Target` form
    /// needs a non-player target and tests its owner.
    CheckClass {
        class_id: Option<i32>,
        affect: AffectType,
        is_within: bool,
    },
    CheckClassList {
        class_ids: Vec<i32>,
        affect: AffectType,
        is_within: bool,
    },
    /// The `Target` form accepts only a non-player target and asks its owner.
    CheckSkillList {
        skill_ids: Vec<i32>,
        affect: AffectType,
    },
    /// The target must be at least `distance` away (a minimum, not a maximum),
    /// in line of sight.
    CheckCastRange {
        distance: i32,
    },
    /// `angle` 0 = back, 180 = front; `range` already includes the extra 15.
    Blink {
        angle: i32,
        range: i32,
    },
    NotOlympiad,
    NotCursed,
    PkCount {
        affect: AffectType,
    },
    TargetMyPledge,
    PeaceZone {
        inside: bool,
    },
    /// `Both` needs the target and the caster each wearing one.
    EquipItem {
        item_ids: Vec<i32>,
        affect: AffectType,
    },
    TargetNoPrivateStore,
    HaveSummon,
    NeedSummonOrPet {
        npc_ids: Vec<i32>,
    },
    HaveSummonedNpc {
        npc_id: i32,
    },
    Subjob,
    AffectedBySkill {
        skill_id: i32,
        skill_level: i32,
    },
    /// With a positive `skill_level`, having only a lower level still passes.
    NotAffectedBySkill {
        skill_id: i32,
        skill_level: i32,
    },
    CheckCrtEffect,
    InSiege {
        residence_ids: Vec<i32>,
    },
    EquipArmor {
        mask: u8,
    },
    EquipSigil,
    EquippedCloakEnchant {
        amount: i32,
    },
    ChangeWeapon,
    /// At most five servitors, and never beside one that costs no summon
    /// points.
    CanSummonMulti {
        summon_points: i32,
    },
    VitalityRoom {
        amount: i32,
    },
    CanRefuelAirship {
        amount: i32,
    },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ResidenceType {
    Castle,
    #[strum(serialize = "CLANHALL")]
    ClanHall,
    Fortress,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum CompanionKind {
    Pet,
    MySummon,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OpExistNpcCondition {
    pub npc_ids: Vec<i32>,
    pub range: i32,
    pub is_around: bool,
}
