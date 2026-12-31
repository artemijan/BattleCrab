use commons::util::lookup;
use enum_ordinalize::Ordinalize;

/// `SkillMastery` stores a stat as this enum's ordinal and reads its `<stat>`
/// by name: the datapack's numbering differs.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Ordinalize, strum::EnumString, strum::IntoStaticStr,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn ordinal, doc = "This enum's discriminant — the value `SkillMastery` stores. **Not** Java's `BaseStat.ordinal()`."))]
#[ordinalize(from_ordinal(pub const fn from_ordinal, doc = "Inverse of [`BaseStat::ordinal`] — `None` for a number no stat has."))]
pub enum BaseStat {
    Str = 0,
    Dex = 1,
    Con = 2,
    Int = 3,
    Wit = 4,
    Men = 5,
    Cha = 6,
    Luc = 7,
}

impl BaseStat {
    const JAVA_ORDER: [BaseStat; 8] = [
        BaseStat::Str,
        BaseStat::Int,
        BaseStat::Dex,
        BaseStat::Wit,
        BaseStat::Con,
        BaseStat::Men,
        BaseStat::Cha,
        BaseStat::Luc,
    ];

    #[must_use]
    pub fn from_java_ordinal(ordinal: i32) -> Option<BaseStat> {
        let index = usize::try_from(ordinal).ok()?;
        Self::JAVA_ORDER.get(index).copied()
    }

    pub(crate) fn java_ordinal(self) -> Option<usize> {
        Self::JAVA_ORDER.iter().position(|&stat| stat == self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BaseStatValues<T> {
    pub str_: T,
    pub dex: T,
    pub con: T,
    pub int_: T,
    pub wit: T,
    pub men: T,
    pub cha: T,
    pub luc: T,
}

impl<T: Copy> BaseStatValues<T> {
    pub fn get(&self, stat: BaseStat) -> T {
        match stat {
            BaseStat::Str => self.str_,
            BaseStat::Dex => self.dex,
            BaseStat::Con => self.con,
            BaseStat::Int => self.int_,
            BaseStat::Wit => self.wit,
            BaseStat::Men => self.men,
            BaseStat::Cha => self.cha,
            BaseStat::Luc => self.luc,
        }
    }
}

impl<T: std::ops::AddAssign> std::ops::AddAssign for BaseStatValues<T> {
    fn add_assign(&mut self, o: Self) {
        self.str_ += o.str_;
        self.dex += o.dex;
        self.con += o.con;
        self.int_ += o.int_;
        self.wit += o.wit;
        self.men += o.men;
        self.cha += o.cha;
        self.luc += o.luc;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Stat {
    PhysicalAttack,
    PhysicalDefence,
    MagicalAttack,
    MagicalDefence,
    PhysicalAttackSpeed,
    MagicAttackSpeed,
    CriticalRate,
    MagicCriticalRate,
    EvasionRate,
    MagicEvasionRate,
    AccuracyCombat,
    AccuracyMagic,
    RunSpeed,
    WalkSpeed,
    SwimRunSpeed,
    SwimWalkSpeed,
    RegenerateHpRate,
    RegenerateMpRate,
    RegenerateCpRate,
    MaxHp,
    MaxMp,
    MaxCp,
    AttackCancel,
    ShieldDefenceRate,
    ShieldDefence,
    AttackCountMax,
    HealEffect,
    HealEffectAdd,
    /// Multiplier on the landing chance of incoming debuffs: below 1 resists.
    ResistAbnormalDebuff,
    /// Not a magnitude: the ordinal of the `BaseStat` that drives the proc
    /// chance; -1 = no mastery.
    SkillMastery,
    SkillMasteryRate,
    /// The ceiling a heal may restore to, based on max HP/CP; skills mostly
    /// lower it.
    MaxRecoverableHp,
    MaxRecoverableCp,
    MaxRecoverableMp,
    MaxCubic,
    TalismanSlots,
    BroochJewels,
    AgathionSlots,
    CraftRate,
    CraftingCritical,
    MaxBuffSlots,
    DamageZoneVuln,
    TransferDamageSummonPercent,
    /// A chance, not a multiplier, that a melee physical skill on the bearer is
    /// countered.
    VengeanceSkillPhysicalDamage,
    /// The chance that a magic skill on the bearer lands on its caster instead.
    VengeanceSkillMagicDamage,
    ManaShieldPercent,
    MaxSummonPoints,
    TransferDamageToPlayer,
    /// Caps every hit when positive, unless the attacker is a GM.
    DamageLimit,
    /// Percent adjustments to damage taken, each floored at -80.
    PvpDamageTaken,
    PveDamageTaken,
    PveDamageTakenMonster,
    PveDamageTakenRaid,
    MaxMomentum,
    MaxSouls,
    HateAttack,
    AutoAttackDamageBonus,
    AddMaxMagicCriticalRate,
    BonusDropRate,
    BonusDropAmount,
    BonusDropAdena,
    BonusSpoilRate,
    BonusRaidPoints,
    FishingExpSpBonus,
    RearDamageRate,
    RealDamageResist,
    InstantKillResist,
    ReflectDamagePercentDefense,
    EnchantRate,
    AdditionalPotionHp,
    AdditionalPotionMp,
    AdditionalPotionCp,
    PhysicalSkillPower,
    MagicalSkillPower,
    SkillPowerAdd,
    PhysicalSkillCriticalDamage,
    DefencePhysicalSkillCriticalDamage,
    PhysicalSkillCriticalDamageAdd,
    DefencePhysicalSkillCriticalDamageAdd,
    CriticalRateSkill,
    /// Multipliers; the bonus is `max(0.05, 1 + (attacker - target))`, a
    /// difference rather than a product.
    PvpPhysicalAttackDamage,
    PvpPhysicalAttackDefence,
    PvpPhysicalSkillDamage,
    PvpPhysicalSkillDefence,
    PvpMagicalSkillDamage,
    PvpMagicalSkillDefence,
    PvePhysicalAttackDamage,
    PvePhysicalAttackDefence,
    PvePhysicalSkillDamage,
    PvePhysicalSkillDefence,
    PveMagicalSkillDamage,
    PveMagicalSkillDefence,
    /// All three are read off the attacker, the defence one included.
    PveRaidPhysicalAttackDefence,
    PveRaidPhysicalSkillDefence,
    PveRaidMagicalSkillDefence,
    DragonWeaponDefence,
    PhysicalPolearmTargetSingle,
    ReduceExpLostByMob,
    ReduceExpLostByPvp,
    ReduceExpLostByRaid,
    ReduceDeathPenaltyByMob,
    ReduceDeathPenaltyByPvp,
    ReduceDeathPenaltyByRaid,
    SphericBarrierRange,
    Breath,
    /// Changes the damage a fall deals, not the safe fall height.
    Fall,
    /// Multiplier on vitality loss; `<= 0` means no loss.
    VitalityConsumeRate,
    VitalityExpRate,
    /// `WeightPenalty` counts extra penalty bands.
    WeightLimit,
    WeightPenalty,
    AbnormalResistPhysical,
    AbnormalResistMagical,
    /// Lower is more resistant to being dispelled.
    ResistDispelBuff,
    CriticalDamage,
    CriticalDamageAdd,
    /// The target's multiplier on the failure term: above 1 lowers the
    /// attacker's success.
    MagicSuccessRes,
    /// The defender's modifier on the attacker's auto-attack crit rate.
    DefenceCriticalRate,
    DefenceCriticalRateAdd,
    DefenceCriticalDamage,
    DefenceCriticalDamageAdd,
    MagicCriticalDamage,
    DefenceMagicCriticalDamage,
    MagicCriticalDamageAdd,
    DefenceMagicCriticalDamageAdd,
    DefenceMagicCriticalRate,
    DefenceMagicCriticalRateAdd,
    /// The incoming skill's magic flag, not the defender, picks which of the
    /// two applies to a debuff.
    ReflectSkillPhysic,
    ReflectSkillMagic,
    /// Bounces damage back; [`Stat::ReflectSkillPhysic`] bounces a whole
    /// debuff.
    ReflectDamagePercent,
    /// Stored as `amount / 100`: 8 reads as 0.08.
    AbsorbDamagePercent,
    /// Sum of `amount * chance`. The proc chance is `min(1, VampiricSum /
    /// (AbsorbDamagePercent * 100) / 100)`.
    VampiricSum,
    AbsorbManaDamagePercent,
    MpVampiricSum,
    /// Multiplies the HP the attacker drains, so a higher value makes the
    /// holder easier to drain, despite the name.
    AbsorbDamageDefence,
    /// Flat bonus on recharges, read off the recipient.
    ManaCharge,
    InventoryNormal,
    StoragePrivate,
    TradeSell,
    TradeBuy,
    RecipeDwarven,
    RecipeCommon,
    PhysicalAttackRange,
    BlowRate,
    FirePower,
    WaterPower,
    WindPower,
    EarthPower,
    HolyPower,
    DarkPower,
    FireRes,
    WaterRes,
    WindRes,
    EarthRes,
    HolyRes,
    DarkRes,
    StatStr,
    StatDex,
    StatCon,
    StatInt,
    StatWit,
    StatMen,
    StatLuc,
    StatCha,
    BonusExp,
    BonusSp,
    /// A `BaseStat` number in datapack order (STR, INT, DEX, WIT, CON, MEN,
    /// CHA, LUC): its bonus replaces STR's in the skill-crit roll.
    StatBonusSkillCritical,
    /// A `BaseStat` number in datapack order: that stat's value over 55 adds to
    /// the base speeds.
    StatBonusSpeed,
    WorldChatPoints,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
pub enum Element {
    Fire,
    Water,
    Wind,
    Earth,
    Holy,
    Dark,
}

impl Element {
    pub const ALL: [Element; 6] = [
        Element::Fire,
        Element::Water,
        Element::Wind,
        Element::Earth,
        Element::Holy,
        Element::Dark,
    ];

    #[must_use]
    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|i| Self::ALL.get(i))
            .copied()
    }

    #[must_use]
    pub fn opposite(self) -> Self {
        let i = self.index();
        Self::ALL[if i.is_multiple_of(2) { i + 1 } else { i - 1 }]
    }

    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn attribute_stat(self, defence: bool) -> Stat {
        let (power, res) = match self {
            Element::Fire => (Stat::FirePower, Stat::FireRes),
            Element::Water => (Stat::WaterPower, Stat::WaterRes),
            Element::Wind => (Stat::WindPower, Stat::WindRes),
            Element::Earth => (Stat::EarthPower, Stat::EarthRes),
            Element::Holy => (Stat::HolyPower, Stat::HolyRes),
            Element::Dark => (Stat::DarkPower, Stat::DarkRes),
        };
        if defence { res } else { power }
    }
}

impl Stat {
    #[must_use]
    pub fn from_xml(name: &str) -> Option<Self> {
        const NAMES: [(&str, Stat); 14] = [
            ("REGENERATE_HP_RATE", Stat::RegenerateHpRate),
            ("REGENERATE_MP_RATE", Stat::RegenerateMpRate),
            ("REGENERATE_CP_RATE", Stat::RegenerateCpRate),
            ("EVASION_RATE", Stat::EvasionRate),
            ("MAX_HP", Stat::MaxHp),
            ("PHYSICAL_ATTACK", Stat::PhysicalAttack),
            ("PHYSICAL_DEFENCE", Stat::PhysicalDefence),
            ("MAGIC_ATTACK", Stat::MagicalAttack),
            ("MAGICAL_DEFENCE", Stat::MagicalDefence),
            ("MAX_MP", Stat::MaxMp),
            ("PHYSICAL_ATTACK_SPEED", Stat::PhysicalAttackSpeed),
            ("MAGIC_ATTACK_SPEED", Stat::MagicAttackSpeed),
            ("CRITICAL_RATE", Stat::CriticalRate),
            ("CRITICAL_DAMAGE", Stat::CriticalDamage),
        ];
        lookup(&NAMES, name)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum MoveType {
    Walking,
    Running,
    Sitting,
    Standing,
}

/// Read against live state at finalize time; move type adds (identity 0),
/// position multiplies (identity 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum StatQualifier {
    MoveType(MoveType),
    Position(crate::model::movement::Position),
    /// Counts only for the element with the strictly highest positive attack
    /// value so far (FIRE when none); merges into the ordinary `add` map.
    StrongestAttackAttribute(Element),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StatModifierType {
    Diff,
    Per,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_stat_ordinals_round_trip() {
        for name in ["STR", "DEX", "CON", "INT", "WIT", "MEN", "CHA", "LUC"] {
            let stat = name.parse::<BaseStat>().expect(name);
            assert_eq!(BaseStat::from_ordinal(stat.ordinal()), Some(stat), "{name}");
        }
        // Ordinal 1 must stay DEX; in the datapack's order it is INT.
        assert_eq!(BaseStat::from_ordinal(1), Some(BaseStat::Dex));
        assert_eq!(BaseStat::Men.ordinal(), 5);
        assert_eq!(BaseStat::from_ordinal(8), None);
        assert_eq!(BaseStat::from_ordinal(-1), None);
    }
}
