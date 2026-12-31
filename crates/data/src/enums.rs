use crate::model::inventory::PaperdollSlot;
use enum_ordinalize::Ordinalize;

/// Ordinals are sent on the wire and stored in `Player.race`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    Ordinalize,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn ordinal, doc = "Java `ordinal()` — the wire value and the stored `Player.race` byte."))]
#[ordinalize(from_ordinal(pub const fn from_ordinal, doc = "Inverse of [`Race::ordinal`] — the stored `Player.race` byte back to the enum (`None` on an out-of-range value)."))]
pub enum Race {
    Human = 0,
    Elf = 1,
    DarkElf = 2,
    Orc = 3,
    Dwarf = 4,
    Kamael = 5,
    Ertheia = 6,
    Animal = 7,
    Beast = 8,
    Bug = 9,
    CastleGuard = 10,
    Construct = 11,
    Demonic = 12,
    Divine = 13,
    Dragon = 14,
    Elemental = 15,
    Etc = 16,
    Fairy = 17,
    Giant = 18,
    Humanoid = 19,
    Mercenary = 20,
    None_ = 21,
    Plant = 22,
    SiegeWeapon = 23,
    Undead = 24,
    Friend = 25,
}

/// In wire order: the declaration order is the mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(usize)]
#[ordinalize(variants(pub const VALUES, doc = "Java `InventorySlot.values()`."))]
#[ordinalize(ordinal(pub const fn mask, doc = "Java `getMask()` — the component bit for `AbstractMaskPacket` masks."))]
pub enum InventorySlot {
    Under,
    REar,
    LEar,
    Neck,
    RFinger,
    LFinger,
    Head,
    RHand,
    LHand,
    Gloves,
    Chest,
    Legs,
    Feet,
    Cloak,
    LRHand,
    Hair,
    Hair2,
    RBracelet,
    LBracelet,
    Agathion1,
    Agathion2,
    Agathion3,
    Agathion4,
    Agathion5,
    Deco1,
    Deco2,
    Deco3,
    Deco4,
    Deco5,
    Deco6,
    Belt,
    Brooch,
    BroochJewel1,
    BroochJewel2,
    BroochJewel3,
    BroochJewel4,
    BroochJewel5,
    BroochJewel6,
}

impl InventorySlot {
    #[must_use]
    pub fn slot(self) -> PaperdollSlot {
        match self {
            Self::Under => PaperdollSlot::Under,
            Self::REar => PaperdollSlot::REar,
            Self::LEar => PaperdollSlot::LEar,
            Self::Neck => PaperdollSlot::Neck,
            Self::RFinger => PaperdollSlot::RFinger,
            Self::LFinger => PaperdollSlot::LFinger,
            Self::Head => PaperdollSlot::Head,
            Self::RHand | Self::LRHand => PaperdollSlot::RHand,
            Self::LHand => PaperdollSlot::LHand,
            Self::Gloves => PaperdollSlot::Gloves,
            Self::Chest => PaperdollSlot::Chest,
            Self::Legs => PaperdollSlot::Legs,
            Self::Feet => PaperdollSlot::Feet,
            Self::Cloak => PaperdollSlot::Cloak,
            Self::Hair => PaperdollSlot::Hair,
            Self::Hair2 => PaperdollSlot::Hair2,
            Self::RBracelet => PaperdollSlot::RBracelet,
            Self::LBracelet => PaperdollSlot::LBracelet,
            Self::Agathion1 => PaperdollSlot::Agathion1,
            Self::Agathion2 => PaperdollSlot::Agathion2,
            Self::Agathion3 => PaperdollSlot::Agathion3,
            Self::Agathion4 => PaperdollSlot::Agathion4,
            Self::Agathion5 => PaperdollSlot::Agathion5,
            Self::Deco1 => PaperdollSlot::Deco1,
            Self::Deco2 => PaperdollSlot::Deco2,
            Self::Deco3 => PaperdollSlot::Deco3,
            Self::Deco4 => PaperdollSlot::Deco4,
            Self::Deco5 => PaperdollSlot::Deco5,
            Self::Deco6 => PaperdollSlot::Deco6,
            Self::Belt => PaperdollSlot::Belt,
            Self::Brooch => PaperdollSlot::Brooch,
            Self::BroochJewel1 => PaperdollSlot::BroochJewel1,
            Self::BroochJewel2 => PaperdollSlot::BroochJewel2,
            Self::BroochJewel3 => PaperdollSlot::BroochJewel3,
            Self::BroochJewel4 => PaperdollSlot::BroochJewel4,
            Self::BroochJewel5 => PaperdollSlot::BroochJewel5,
            Self::BroochJewel6 => PaperdollSlot::BroochJewel6,
        }
    }
}

/// Declaration order is the component mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(usize)]
#[ordinalize(variants(pub const VALUES, doc = "Java `UserInfoType.values()`."))]
#[ordinalize(ordinal(pub const fn mask, doc = "Java `getMask()` — the component bit for `AbstractMaskPacket` masks."))]
pub enum UserInfoType {
    Relation,
    BasicInfo,
    BaseStats,
    MaxHpCpMp,
    CurrentHpMpCpExpSp,
    EnchantLevel,
    Appearance,
    Status,
    Stats,
    Elementals,
    Position,
    Speed,
    Multiplier,
    ColRadiusHeight,
    AtkElemental,
    Clan,
    Social,
    VitaFame,
    Slots,
    Movements,
    Color,
    InventoryLimit,
    TrueHero,
}

impl UserInfoType {
    #[must_use]
    #[expect(
        clippy::match_same_arms,
        reason = "one row per block, as in Java's enum"
    )]
    pub fn block_length(self) -> i32 {
        match self {
            Self::Relation => 4,
            Self::BasicInfo => 16,
            Self::BaseStats => 18,
            Self::MaxHpCpMp => 14,
            Self::CurrentHpMpCpExpSp => 38,
            Self::EnchantLevel => 4,
            Self::Appearance => 15,
            Self::Status => 6,
            Self::Stats => 56,
            Self::Elementals => 14,
            Self::Position => 18,
            Self::Speed => 18,
            Self::Multiplier => 18,
            Self::ColRadiusHeight => 18,
            Self::AtkElemental => 5,
            Self::Clan => 32,
            Self::Social => 22,
            Self::VitaFame => 15,
            Self::Slots => 9,
            Self::Movements => 4,
            Self::Color => 10,
            Self::InventoryLimit => 9,
            Self::TrueHero => 9,
        }
    }
}

/// The component bits are not contiguous, hence the explicit discriminants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcInfoType {
    Id = 0x00,
    Attackable = 0x01,
    Relations = 0x02,
    Name = 0x03,
    Position = 0x04,
    Heading = 0x05,
    VehicleId = 0x06,
    AtkCastSpeed = 0x07,
    SpeedMultiplier = 0x08,
    Equipped = 0x09,
    StopMode = 0x0A,
    MoveMode = 0x0B,
    SwimOrFly = 0x0E,
    Team = 0x0F,
    Enchant = 0x10,
    Flying = 0x11,
    CloneObj = 0x12,
    PetEvolutionId = 0x13,
    DisplayEffect = 0x16,
    Transformation = 0x17,
    CurrentHp = 0x18,
    CurrentMp = 0x19,
    MaxHp = 0x1A,
    MaxMp = 0x1B,
    Summoned = 0x1C,
    FollowInfo = 0x1D,
    Title = 0x1E,
    NameNpcStringId = 0x1F,
    TitleNpcStringId = 0x20,
    PvpFlag = 0x21,
    Reputation = 0x22,
    Clan = 0x23,
    Abnormals = 0x24,
    VisualState = 0x25,
}

impl NpcInfoType {
    #[must_use]
    pub fn mask(self) -> usize {
        self as usize
    }

    #[must_use]
    #[expect(
        clippy::match_same_arms,
        reason = "one row per block, as in Java's enum"
    )]
    pub fn block_length(self) -> i32 {
        match self {
            Self::Id => 4,
            Self::Attackable => 1,
            Self::Relations => 4,
            Self::Name => 2,
            Self::Position => 12,
            Self::Heading => 4,
            Self::VehicleId => 4,
            Self::AtkCastSpeed => 8,
            Self::SpeedMultiplier => 8,
            Self::Equipped => 12,
            Self::StopMode => 1,
            Self::MoveMode => 1,
            Self::SwimOrFly => 1,
            Self::Team => 1,
            Self::Enchant => 4,
            Self::Flying => 4,
            Self::CloneObj => 4,
            Self::PetEvolutionId => 4,
            Self::DisplayEffect => 4,
            Self::Transformation => 4,
            Self::CurrentHp => 4,
            Self::CurrentMp => 4,
            Self::MaxHp => 4,
            Self::MaxMp => 4,
            Self::Summoned => 1,
            Self::FollowInfo => 8,
            Self::Title => 2,
            Self::NameNpcStringId => 4,
            Self::TitleNpcStringId => 4,
            Self::PvpFlag => 1,
            Self::Reputation => 4,
            Self::Clan => 20,
            Self::Abnormals => 0,
            Self::VisualState => 1,
        }
    }
}

/// Discriminants are the client's channel ids. The names must cover every one
/// `BanChatChannels` uses, or that channel silently drops from the ban list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ordinalize, strum::EnumString)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn client_id, doc = "The `Say2`/`CreatureSay` channel id (Java `ChatType.getClientId()`, which on this chronicle is the ordinal)."))]
#[ordinalize(from_ordinal(pub const fn from_client_id, doc = "Inverse of [`ChatType::client_id`] — `None` for a channel this port doesn't handle."))]
pub enum ChatType {
    General = 0,
    Shout = 1,
    #[strum(serialize = "WHISPER", serialize = "TELL")]
    Whisper = 2,
    Party = 3,
    Clan = 4,
    PetitionPlayer = 6,
    PetitionGm = 7,
    Trade = 8,
    #[strum(serialize = "PARTYMATCH_ROOM")]
    PartyMatchRoom = 14,
    PartyroomCommander = 15,
    PartyroomAll = 16,
    Alliance = 9,
    HeroVoice = 17,
    Announcement = 10,
    #[strum(disabled)]
    CriticalAnnounce = 18,
    Boat = 11,
    #[strum(disabled)]
    Battlefield = 20,
    #[strum(disabled)]
    NpcGeneral = 22,
    #[strum(disabled)]
    NpcShout = 23,
    World = 25,
}

/// The ordinal is the wire value, so a missing variant would shift the rest.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
#[repr(i32)]
pub enum FlyType {
    ThrowUp = 0,
    ThrowHorizontal = 1,
    Dummy = 2,
    Charge = 3,
    PushHorizontal = 4,
    JumpEffected = 5,
    NotUsed = 6,
    PushDownHorizontal = 7,
    WarpBack = 8,
    WarpForward = 9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdminTeleportType {
    #[default]
    Normal,
    Demonic,
    Sayune,
    /// Sticky: every click charges until `//teleto end`.
    Charge,
    ZonePoint,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
pub enum Faction {
    BlackbirdClan,
    MotherTreeGuardians,
    GiantTrackers,
    UnworldlyVisitors,
    KingdomRoyalGuards,
    FishingGuild,
    HuntersGuild,
    AdventureGuild,
}

impl Faction {
    pub const ALL: [Faction; 8] = [
        Faction::BlackbirdClan,
        Faction::MotherTreeGuardians,
        Faction::GiantTrackers,
        Faction::UnworldlyVisitors,
        Faction::KingdomRoyalGuards,
        Faction::FishingGuild,
        Faction::HuntersGuild,
        Faction::AdventureGuild,
    ];

    #[must_use]
    pub fn id(self) -> i32 {
        self as i32 + 1
    }

    #[must_use]
    pub fn points(self) -> &'static [i32] {
        match self {
            Self::BlackbirdClan => &[200, 1200, 3200, 6200, 11200, 19200, 30200],
            Self::MotherTreeGuardians => &[100, 1000, 2800, 5500, 10000, 17200, 27100],
            Self::GiantTrackers => &[200, 1350, 3650, 7100, 12850, 22050, 34700],
            Self::UnworldlyVisitors => &[100, 1200, 3400, 6700, 12200, 21000, 33100],
            Self::KingdomRoyalGuards => &[
                100, 900, 2500, 4900, 8100, 12100, 16900, 22500, 29700, 38500, 48900,
            ],
            Self::FishingGuild => &[100, 7300, 18100, 32500, 53500, 78700, 106_700],
            Self::HuntersGuild | Self::AdventureGuild => {
                &[200, 4000, 9600, 19900, 32500, 47200, 64000]
            }
        }
    }

    #[must_use]
    pub fn level_at(self, points: i32) -> usize {
        self.points().iter().position(|&p| points <= p).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_type_ids_match_java_and_round_trip() {
        let expected = [
            (ChatType::General, 0),
            (ChatType::Shout, 1),
            (ChatType::Whisper, 2),
            (ChatType::Party, 3),
            (ChatType::Clan, 4),
            (ChatType::PetitionPlayer, 6),
            (ChatType::PetitionGm, 7),
            (ChatType::Trade, 8),
            (ChatType::Alliance, 9),
            (ChatType::Announcement, 10),
            (ChatType::Boat, 11),
            (ChatType::PartyMatchRoom, 14),
            (ChatType::PartyroomCommander, 15),
            (ChatType::PartyroomAll, 16),
            (ChatType::HeroVoice, 17),
            (ChatType::CriticalAnnounce, 18),
            (ChatType::NpcGeneral, 22),
            (ChatType::NpcShout, 23),
            (ChatType::World, 25),
        ];
        for (channel, id) in expected {
            assert_eq!(channel.client_id(), id, "{channel:?}");
            assert_eq!(ChatType::from_client_id(id), Some(channel));
        }
        for id in [i32::MIN, -1, 5, 12, 13, 19, 24, 26, i32::MAX] {
            assert_eq!(ChatType::from_client_id(id), None, "{id}");
        }
    }

    #[test]
    fn mask_enums_are_index_aligned() {
        assert_eq!(InventorySlot::VALUES.len(), 38);
        for (i, slot) in InventorySlot::VALUES.iter().enumerate() {
            assert_eq!(slot.mask(), i, "{slot:?}");
        }
        assert_eq!(InventorySlot::Under.mask(), 0);
        assert_eq!(InventorySlot::LRHand.mask(), 14);
        assert_eq!(InventorySlot::Agathion1.mask(), 19);
        assert_eq!(InventorySlot::Deco1.mask(), 24);
        assert_eq!(InventorySlot::BroochJewel6.mask(), 37);

        assert_eq!(UserInfoType::VALUES.len(), 23);
        for (i, block) in UserInfoType::VALUES.iter().enumerate() {
            assert_eq!(block.mask(), i, "{block:?}");
        }
        assert_eq!(UserInfoType::Relation.mask(), 0);
        assert_eq!(UserInfoType::TrueHero.mask(), 22);
    }

    #[test]
    fn race_ordinals_match_java() {
        let playable = [
            (Race::Human, 0),
            (Race::Elf, 1),
            (Race::DarkElf, 2),
            (Race::Orc, 3),
            (Race::Dwarf, 4),
            (Race::Kamael, 5),
            (Race::Ertheia, 6),
        ];
        for (race, ordinal) in playable {
            assert_eq!(race.ordinal(), ordinal, "{race:?}");
            assert_eq!(Race::from_ordinal(ordinal), Some(race));
        }
        assert_eq!(Race::Friend.ordinal(), 25);
        assert_eq!(Race::from_ordinal(26), None);
        assert_eq!(Race::from_ordinal(-1), None);
    }
}
