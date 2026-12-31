#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
pub enum ItemKind {
    Weapon,
    Armor,
    #[default]
    Etc,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "UPPERCASE", ascii_case_insensitive)]
pub enum ArmorType {
    #[default]
    None,
    Light,
    Heavy,
    Magic,
    Sigil,
    Shield,
}

impl ArmorType {
    #[must_use]
    pub const fn mask_bit(self) -> u8 {
        1 << self as u8
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "UPPERCASE", ascii_case_insensitive)]
pub enum WeaponType {
    /// No weapon or not a combat type; mask 0, so it never matches a
    /// `<weaponType>` condition.
    #[default]
    None,
    Sword,
    Blunt,
    Dagger,
    Bow,
    Crossbow,
    Pole,
    Fist,
    Dual,
    DualBlunt,
    DualDagger,
    DualFist,
    Rapier,
    AncientSword,
    TwoHandCrossbow,
    FishingRod,
    Etc,
}

impl WeaponType {
    #[must_use]
    pub const fn mask_bit(self) -> u32 {
        (1 << self as u32) >> 1
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "UPPERCASE", ascii_case_insensitive)]
pub enum CrystalType {
    #[default]
    None,
    D,
    C,
    B,
    A,
    S,
    S80,
    S84,
    R,
    R95,
    R99,
    Event,
}

impl CrystalType {
    #[must_use]
    pub fn plus(self) -> CrystalType {
        match self {
            CrystalType::S80 | CrystalType::S84 => CrystalType::S,
            CrystalType::R95 | CrystalType::R99 => CrystalType::R,
            other => other,
        }
    }

    #[must_use]
    pub fn level(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub fn crystal_item_id(self) -> Option<i32> {
        Some(match self {
            CrystalType::D => 1458,
            CrystalType::C => 1459,
            CrystalType::B => 1460,
            CrystalType::A => 1461,
            CrystalType::S | CrystalType::S80 | CrystalType::S84 => 1462,
            CrystalType::R | CrystalType::R95 | CrystalType::R99 => 17371,
            _ => return None,
        })
    }

    #[must_use]
    pub fn required_crystallize_level(self) -> i32 {
        match self.plus() {
            CrystalType::D => 1,
            CrystalType::C => 2,
            CrystalType::B => 3,
            CrystalType::A => 4,
            CrystalType::S => 5,
            CrystalType::R => 6,
            _ => 0,
        }
    }

    #[must_use]
    pub fn crystal_enchant_bonus(self, weapon: bool) -> i32 {
        let (armor, weapon_bonus) = match self {
            CrystalType::D => (11, 90),
            CrystalType::C => (6, 45),
            CrystalType::B => (11, 67),
            CrystalType::A => (20, 145),
            CrystalType::S | CrystalType::S80 | CrystalType::S84 => (25, 250),
            CrystalType::R | CrystalType::R95 | CrystalType::R99 => (30, 500),
            CrystalType::None | CrystalType::Event => (0, 0),
        };
        if weapon { weapon_bonus } else { armor }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
pub enum ItemHandler {
    #[default]
    None,
    ExtractableItems,
    ItemSkills,
    /// The same cast as `ItemSkills` without the Olympiad guard.
    ItemSkillsTemplate,
    Elixir,
    Seed,
    SoulShots,
    SpiritShot,
    BlessedSpiritShot,
    EnchantScrolls,
    Appearance,
    EnchantAttribute,
    ChangeAttributeCrystal,
    Recipes,
    BeastSoulShot,
    BeastSpiritShot,
    FishShots,
    SummonItems,
    Book,
    RollingDice,
    MercTicket,
    PetFood,
    NicknameColor,
    Bypass,
    CharmOfCourage,
    FatedSupportBox,
    PaulinasSupportBox,
    Harvester,
    Maps,
    Calculator,
    SpecialXMas,
}

impl ItemHandler {
    #[must_use]
    pub fn is_soulshot(self) -> bool {
        matches!(self, ItemHandler::SoulShots | ItemHandler::BeastSoulShot)
    }

    #[must_use]
    pub fn is_spiritshot(self) -> bool {
        matches!(
            self,
            ItemHandler::SpiritShot | ItemHandler::BlessedSpiritShot | ItemHandler::BeastSpiritShot
        )
    }

    #[must_use]
    pub fn is_fishshot(self) -> bool {
        matches!(self, ItemHandler::FishShots)
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionType {
    #[default]
    None,
    Other,
    Capsule,
    SkillReduce,
    /// Destroyed only when the cast lands, never by the item handler.
    SkillReduceOnSkillSuccess,
    SummonSoulshot,
    SummonSpiritshot,
    StartQuest,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum EtcItemType {
    #[default]
    Other,
    Arrow,
    Bolt,
    Lure,
    CastleGuard,
    EnchtWp,
    EnchtAm,
    BlessEnchtWp,
    BlessEnchtAm,
    BlessEnchtAmDown,
    GiantEnchtWp,
    GiantEnchtAm,
    EnchtAttrCrystalEnchantWp,
    EnchtAttrCrystalEnchantAm,
    EnchtAttrAncientCrystalEnchantWp,
    EnchtAttrAncientCrystalEnchantAm,
    EnchtAttrIncPropEnchtWp,
    EnchtAttrIncPropEnchtAm,
    BlessedEnchtAttrIncPropEnchtWp,
    BlessedEnchtAttrIncPropEnchtAm,
    GiantEnchtAttrIncPropEnchtWp,
    GiantEnchtAttrIncPropEnchtAm,
    BlessedGiantEnchtAttrIncPropEnchtWp,
    BlessedGiantEnchtAttrIncPropEnchtAm,
    Potion,
    Elixir,
    Scroll,
    EnchtAttrRune,
    Recipe,
    Material,
    Soulshot,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the boolean fields of Java's `EnchantScroll` and `EnchantSupportItem`"
)]
pub struct EnchantTraits {
    pub weapon: bool,
    pub blessed: bool,
    pub blessed_down: bool,
    pub giant: bool,
    pub safe: bool,
}

impl EtcItemType {
    #[must_use]
    pub fn enchant_traits(self) -> EnchantTraits {
        EnchantTraits {
            weapon: matches!(
                self,
                EtcItemType::EnchtWp
                    | EtcItemType::BlessEnchtWp
                    | EtcItemType::GiantEnchtWp
                    | EtcItemType::EnchtAttrAncientCrystalEnchantWp
                    | EtcItemType::EnchtAttrIncPropEnchtWp
                    | EtcItemType::BlessedEnchtAttrIncPropEnchtWp
                    | EtcItemType::GiantEnchtAttrIncPropEnchtWp
                    | EtcItemType::BlessedGiantEnchtAttrIncPropEnchtWp
            ),
            blessed: matches!(
                self,
                EtcItemType::BlessEnchtWp
                    | EtcItemType::BlessEnchtAm
                    | EtcItemType::BlessedEnchtAttrIncPropEnchtWp
                    | EtcItemType::BlessedEnchtAttrIncPropEnchtAm
                    | EtcItemType::BlessedGiantEnchtAttrIncPropEnchtWp
                    | EtcItemType::BlessedGiantEnchtAttrIncPropEnchtAm
            ),
            blessed_down: self == EtcItemType::BlessEnchtAmDown,
            giant: matches!(
                self,
                EtcItemType::GiantEnchtWp
                    | EtcItemType::GiantEnchtAm
                    | EtcItemType::GiantEnchtAttrIncPropEnchtWp
                    | EtcItemType::GiantEnchtAttrIncPropEnchtAm
                    | EtcItemType::BlessedGiantEnchtAttrIncPropEnchtWp
                    | EtcItemType::BlessedGiantEnchtAttrIncPropEnchtAm
            ),
            safe: matches!(
                self,
                EtcItemType::EnchtAttrCrystalEnchantWp
                    | EtcItemType::EnchtAttrCrystalEnchantAm
                    | EtcItemType::EnchtAttrAncientCrystalEnchantWp
                    | EtcItemType::EnchtAttrAncientCrystalEnchantAm
            ),
        }
    }
}

pub const COMMISSION_OTHER_ITEM: i32 = 59;

pub const COMMISSION_ITEM_TYPES: [(&str, i32); 58] = [
    ("ONE_HAND_SWORD", 1),
    ("ONE_HAND_MAGIC_SWORD", 2),
    ("DAGGER", 3),
    ("RAPIER", 4),
    ("TWO_HAND_SWORD", 5),
    ("ANCIENT_SWORD", 6),
    ("DUALSWORD", 7),
    ("DUAL_DAGGER", 8),
    ("BLUNT_WEAPON", 9),
    ("ONE_HAND_MAGIC_BLUNT_WEAPON", 10),
    ("TWO_HAND_BLUNT_WEAPON", 11),
    ("TWO_HAND_MAGIC_BLUNT_WEAPON", 12),
    ("DUAL_BLUNT_WEAPON", 13),
    ("BOW", 14),
    ("CROSSBOW", 15),
    ("FIST_WEAPON", 16),
    ("SPEAR", 17),
    ("OTHER_WEAPON", 18),
    ("HELMET", 19),
    ("ARMOR_TOP", 20),
    ("ARMOR_PANTS", 21),
    ("FULL_BODY", 22),
    ("GLOVES", 23),
    ("FEET", 24),
    ("SHIELD", 25),
    ("SIGIL", 26),
    ("UNDERWEAR", 27),
    ("CLOAK", 28),
    ("RING", 29),
    ("EARRING", 30),
    ("NECKLACE", 31),
    ("BELT", 32),
    ("BRACELET", 33),
    ("HAIR_ACCESSORY", 34),
    ("POTION", 35),
    ("SCROLL_ENCHANT_WEAPON", 36),
    ("SCROLL_ENCHANT_ARMOR", 37),
    ("SCROLL_OTHER", 38),
    ("SOULSHOT", 39),
    ("SPIRITSHOT", 40),
    ("PET_EQUIPMENT", 42),
    ("PET_SUPPLIES", 43),
    ("CRYSTAL", 44),
    ("RECIPE", 45),
    ("MAJOR_CRAFTING_INGREDIENTS", 46),
    ("LIFE_STONE", 47),
    ("SOUL_CRYSTAL", 48),
    ("ATTRIBUTE_STONE", 49),
    ("WEAPON_ENCHANT_STONE", 50),
    ("ARMOR_ENCHANT_STONE", 51),
    ("SPELLBOOK", 52),
    ("GEMSTONE", 53),
    ("POUCH", 54),
    ("PIN", 55),
    ("MAGIC_RUNE_CLIP", 56),
    ("MAGIC_ORNAMENT", 57),
    ("DYES", 58),
    ("OTHER_ITEM", 59),
];
