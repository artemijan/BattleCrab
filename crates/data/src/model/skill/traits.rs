//! Java `TraitType` (`enums/TraitType.java`) — the attack/defence trait pairs
//! a skill can carry, plus the weapon/weakness groupings built on them.

/// Java `enums/TraitType` — the tag a debuff carries (`<trait>`) and the tag a
/// resistance buff raises (`DefenceTrait`'s params). The numeric group is
/// Java's `_type`, and it decides how `calcGeneralTraitBonus` treats the pair:
///
/// - **3** (`SHOCK`, `HOLD`, `SLEEP`, `POISON`, `DERANGEMENT`, `PARALYZE`,
///   `BLEED`, `DEATH`, …) — a plain resistance: the target's defence applies
///   with no attacker-side requirement. **This is the group the dist uses**:
///   304 skills carry `<trait>SHOCK</trait>`, 194 `DERANGEMENT`, and the
///   learnable Stun/Mental/Poison resistances defend exactly these.
/// - **2** (the `*_WEAKNESS` family) — needs the *attacker* to carry a matching
///   `AttackTrait` as well, which is why "Detect Beast Weakness" is inert on
///   this dist (nothing gives a monster the paired `DefenceTrait`).
/// - **1** (weapon types) and **0** (`NONE`) — never resisted this way.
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
    /// Group 3 — the resistable debuff traits this dist actually uses.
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
    /// Group 2 — the creature-category weaknesses (attacker-gated).
    #[strum(disabled)]
    Weakness(WeaknessTrait),
    /// Group 1 — the weapon types (and `ETC`). Distinct values so a bearer's
    /// SWORD and DAGGER resistances can't fold into one bucket, which
    /// `calcWeaponTraitBonus` reads to soften hits from that weapon type
    /// (Deflect Arrow's BOW, Provoke's negative POLE).
    #[strum(disabled)]
    Weapon(WeaponTrait),
    /// Anything unrecognised — treated as group 1, i.e. never resisted.
    #[strum(disabled)]
    Other,
}

/// The `*_WEAKNESS` members of `TraitType`, kept as one variant so the enum
/// stays small; they all share group 2 and the same attacker-gated rule. The
/// two whose name lacks the suffix are read by [`TraitType::from_xml`].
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

/// Java's group-1 `TraitType` members: the weapon types a `DefenceTrait` can
/// name, plus `ETC` (which 61 skills declare as their `<trait>`).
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
    /// Java's `TraitType.getAllWeakness()` — the group-2 members, in Java's own
    /// order (the product is commutative, but the list is the authority on
    /// *which* traits count as a weakness).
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

    /// Java `WeaponType.getTraitType()` — every weapon type *is* a trait, which
    /// is what `calcWeaponTraitBonus` looks the target's defence up by. The
    /// types Java maps to `NONE` (fishing rod, flag) stay `None`.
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
            // Java maps `WeaponType.NONE`/`FISHINGROD` to `TraitType.NONE`. A
            // bare-handed player's attack type is NONE (its fist template
            // names no type); an NPC's falls back to its template's.
            W::None | W::FishingRod => Self::None,
        }
    }

    /// Java's `TraitType._type`.
    #[must_use]
    pub fn group(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Weakness(_) => 2,
            Self::Weapon(_) | Self::Other => 1,
            _ => 3,
        }
    }

    /// Parse a `<trait>` tag or a `DefenceTrait` param name. Unknown names fall
    /// to [`TraitType::Other`] (group 1) rather than being dropped, so a later
    /// chronicle's trait can't silently read as `None` and skip the gate.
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
