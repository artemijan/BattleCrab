/// The group decides the resistance: 3 is a plain one; 2 (weaknesses) applies
/// only when the attacker has the matching `AttackTrait`; 1 (weapons) and 0 are
/// never resisted as debuffs.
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
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum TraitType {
    #[default]
    None,
    Poison,
    Hold,
    Bleed,
    Sleep,
    Shock,
    Derangement,
    Paralyze,
    Death,
    Boss,
    CriticalPoison,
    RootPhysically,
    RootMagically,
    TurnStone,
    Gust,
    PhysicalBlockade,
    Target,
    PhysicalWeakness,
    MagicalWeakness,
    Knockback,
    Knockdown,
    Pull,
    Hate,
    Aggression,
    Airbind,
    Disarm,
    Deport,
    Changebody,
    Zone,
    Psychic,
    #[strum(disabled)]
    Weakness(WeaknessTrait),
    #[strum(disabled)]
    Weapon(WeaponTrait),
    #[strum(disabled)]
    Other,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum WeaknessTrait {
    Bug,
    Animal,
    Plant,
    Beast,
    Dragon,
    Giant,
    Construct,
    #[strum(disabled)]
    Valakas,
    #[strum(disabled)]
    Anesthesia,
    Demonic,
    Divine,
    Elemental,
    Fairy,
    Human,
    Humanoid,
    Undead,
    Embryo,
    Spirit,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "UPPERCASE")]
pub enum WeaponTrait {
    Sword,
    Blunt,
    Dagger,
    Pole,
    Fist,
    Bow,
    Etc,
    Dual,
    DualFist,
    Rapier,
    Crossbow,
    AncientSword,
    DualDagger,
    DualBlunt,
    TwoHandCrossbow,
}

impl TraitType {
    pub const ALL_WEAKNESS: [TraitType; 18] = {
        use WeaknessTrait as W;
        [
            TraitType::Weakness(W::Bug),
            TraitType::Weakness(W::Animal),
            TraitType::Weakness(W::Plant),
            TraitType::Weakness(W::Beast),
            TraitType::Weakness(W::Dragon),
            TraitType::Weakness(W::Giant),
            TraitType::Weakness(W::Construct),
            TraitType::Weakness(W::Valakas),
            TraitType::Weakness(W::Anesthesia),
            TraitType::Weakness(W::Demonic),
            TraitType::Weakness(W::Divine),
            TraitType::Weakness(W::Elemental),
            TraitType::Weakness(W::Fairy),
            TraitType::Weakness(W::Human),
            TraitType::Weakness(W::Humanoid),
            TraitType::Weakness(W::Undead),
            TraitType::Weakness(W::Embryo),
            TraitType::Weakness(W::Spirit),
        ]
    };

    #[must_use]
    pub fn of_weapon(weapon: crate::item_data::kinds::WeaponType) -> Self {
        use crate::item_data::kinds::WeaponType as W;
        use WeaponTrait as P;
        match weapon {
            W::Sword => Self::Weapon(P::Sword),
            W::Blunt => Self::Weapon(P::Blunt),
            W::Dagger => Self::Weapon(P::Dagger),
            W::Pole => Self::Weapon(P::Pole),
            W::DualFist => Self::Weapon(P::DualFist),
            W::Bow => Self::Weapon(P::Bow),
            W::Dual => Self::Weapon(P::Dual),
            W::DualBlunt => Self::Weapon(P::DualBlunt),
            W::Fist => Self::Weapon(P::Fist),
            W::Rapier => Self::Weapon(P::Rapier),
            W::Crossbow => Self::Weapon(P::Crossbow),
            W::AncientSword => Self::Weapon(P::AncientSword),
            W::DualDagger => Self::Weapon(P::DualDagger),
            W::TwoHandCrossbow => Self::Weapon(P::TwoHandCrossbow),
            W::Etc => Self::Weapon(P::Etc),
            W::None | W::FishingRod => Self::None,
        }
    }

    #[must_use]
    pub fn group(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Weakness(_) => 2,
            Self::Weapon(_) | Self::Other => 1,
            _ => 3,
        }
    }

    /// Unknown names become `Other` (never resisted), not `None`, so they
    /// cannot silently skip the gate.
    #[must_use]
    pub fn from_xml(name: &str) -> Self {
        let weakness = name.strip_suffix("_WEAKNESS").and_then(|n| n.parse().ok());
        if let Some(weakness) = weakness {
            return Self::Weakness(weakness);
        }
        match name {
            "VALAKAS" => Self::Weakness(WeaknessTrait::Valakas),
            "ANESTHESIA" => Self::Weakness(WeaknessTrait::Anesthesia),
            _ => name
                .parse()
                .or_else(|_| name.parse().map(Self::Weapon))
                .unwrap_or(Self::Other),
        }
    }
}
