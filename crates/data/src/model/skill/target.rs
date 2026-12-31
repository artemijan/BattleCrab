/// An operate type not listed here reads as `Other` and cannot be cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OperateType {
    Active,
    Passive,
    Toggle,
    /// The payload comes from `channeling_effects` ticks during the cast bar.
    /// Cast time is static: attack speed does not scale it.
    Channeling,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SkillFly {
    ToTarget,
    Back,
    TargetLeft,
    TargetRight,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum TargetType {
    Self_,
    MyParty,
    Target,
    Enemy,
    EnemyOnly,
    /// The inverse of `Enemy`: refuses auto-attackable targets, with no
    /// force-use override. Self is allowed, and so are dead targets.
    EnemyNot,
    /// Returns the caster, like `SELF` without the peace-zone gate.
    None_,
    PcBody,
    NpcBody,
    /// Aimed at the stored ground point; resolves to the caster as a
    /// placeholder. Players only.
    Ground,
    Others,
    /// The selected door or chest, with no range, line-of-sight, peace-zone or
    /// alive check.
    DoorTreasure,
    /// Servitors only: a player who has just a pet targets nothing.
    Summon,
    /// A servitor casting it gets its owner, never the owner's current
    /// selection.
    OwnerPet,
    #[strum(serialize = "HOLYTHING")]
    HolyThing,
    Artillery,
    AdvanceBase,
    FortressFlagpole,
    /// Resolves to nothing: these skills are driven by item handlers.
    Item,
    MyMentor,
    WyvernTarget,
    #[strum(disabled)]
    Other,
}

impl TargetType {
    /// These fail with a bare `ActionFailed`, without telling the caster why.
    #[must_use]
    pub fn resolves_to_nothing(self) -> bool {
        matches!(self, Self::Item | Self::WyvernTarget | Self::Other)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum AffectScope {
    #[strum(serialize = "SINGLE", serialize = "NONE")]
    Single,
    Range,
    PointBlank,
    Party,
    Pledge,
    /// The fan can miss the primary target.
    Fan,
    /// `Fan` without the corpse-target exemption and without the primary target
    /// bypassing the affect-object filter.
    #[strum(serialize = "FAN_PB")]
    FanPointBlank,
    Square,
    #[strum(serialize = "SQUARE_PB")]
    SquarePointBlank,
    /// A ring around the target; the target itself is never affected.
    RingRange,
    DeadPledge,
    DeadParty,
    DeadUnion,
    PartyPledge,
    DeadPartyPledge,
    RangeSortByHp,
    SummonExceptMaster,
    #[strum(serialize = "STATIC_OBJECT_SCOPE")]
    StaticObject,
    /// `VALAKAS_SCOPE` (Valakas Meteor Storm 4690) / `WYVERN_SCOPE` (Wyvern
    /// Breath 4289): both Java handlers are an empty body under a "TODO
    /// Unknown affect scope", so the cast affects **nobody**.
    #[strum(serialize = "VALAKAS_SCOPE")]
    Valakas,
    #[strum(serialize = "WYVERN_SCOPE")]
    Wyvern,
    #[strum(disabled)]
    Other,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum AffectObject {
    All,
    NotFriend,
    NotFriendPc,
    Friend,
    FriendPc,
    Clan,
    UndeadRealEnemy,
    Invisible,
    #[strum(serialize = "OBJECT_DEAD_NPC_BODY")]
    DeadNpcBody,
    /// `HIDDEN_PLACE` (Nornil's Power 2353) — Java's handler is a bare
    /// `return false` under a "What is this?" TODO, so nothing ever passes.
    HiddenPlace,
    WyvernObject,
    #[strum(disabled)]
    Other,
}
