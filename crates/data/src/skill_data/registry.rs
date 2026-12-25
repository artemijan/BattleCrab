//! The effect-name tables the effect builder reads: `EFFECT_REGISTRY` (the
//! generic stat modifiers), `PERCENT_EFFECTS` (built as `PER` whatever the XML
//! says) and `StatUp`'s stat names.

use crate::model::stats::Stat;

/// `<effect name="X">` → the `Stat` it modifies (Java: the concrete effect
/// class name, e.g. `PAtk.java` → `Stat.PHYSICAL_ATTACK`). Only the handful of
/// generic `AbstractStatEffect`-style modifiers live here; the
/// non-stat-modifier effect kinds grew into `build.rs`'s dedicated arms over
/// G9–G34, and what remains unregistered is inventoried by the coverage
/// census (`deferral_markers…`'s sibling tests), not by this comment.
pub(crate) const EFFECT_REGISTRY: &[(&str, Stat)] = &[
    // Salvation's `PhysicalAttack`/`MagicalAttack` are the P.Atk/M.Atk stat
    // effects (Interlude's `PAtk`/`MAtk`); the damage handlers that used to
    // carry these names are now `PhysicalDamage`/`MagicalDamage`.
    ("PhysicalAttack", Stat::PhysicalAttack),
    ("PhysicalDefence", Stat::PhysicalDefence),
    ("MagicalAttack", Stat::MagicalAttack),
    ("MagicalDefence", Stat::MagicalDefence),
    ("PhysicalAttackSpeed", Stat::PhysicalAttackSpeed),
    ("MagicalAttackSpeed", Stat::MagicAttackSpeed),
    ("CriticalRate", Stat::CriticalRate),
    ("MagicCriticalRate", Stat::MagicCriticalRate),
    ("PhysicalEvasion", Stat::EvasionRate),
    ("MagicalEvasion", Stat::MagicEvasionRate),
    ("Accuracy", Stat::AccuracyCombat),
    ("MagicAccuracy", Stat::AccuracyMagic),
    ("MaxHp", Stat::MaxHp),
    ("MaxMp", Stat::MaxMp),
    ("MaxCp", Stat::MaxCp),
    ("HpRegen", Stat::RegenerateHpRate),
    ("MpRegen", Stat::RegenerateMpRate),
    ("CpRegen", Stat::RegenerateCpRate),
    // Concentration (1078) and the like: `ReduceCancel` → `Stat.ATTACK_CANCEL`.
    // Without this the effect fell through, produced no stat modifier, and the
    // buff was dropped whole at `apply_skill_effects`' empty-effects guard — so
    // the buff never landed (the community-board "Concentration doesn't work").
    ("ReduceCancel", Stat::AttackCancel),
    // Blessed Shield (1243): `ShieldDefenceRate` → `Stat.SHIELD_DEFENCE_RATE`
    // (single-stat `AbstractStatEffect`). Without this the effect fell through,
    // produced no modifier, and the buff was dropped whole at the empty-effects
    // guard (community-board "Blessed Shield doesn't apply"). `CriticalDamage`
    // is NOT here — it is two-stat (mul/add by mode), handled in a match arm.
    ("ShieldDefenceRate", Stat::ShieldDefenceRate),
    // Shield Mastery (153, a widely-learned shield-user passive), Shield
    // Fortress (322), Knighthood (429), …: `ShieldDefence` →
    // `Stat.SHIELD_DEFENCE` (single-stat `AbstractStatEffect`), folded into
    // `shield_stats` alongside `ShieldDefenceRate` above.
    ("ShieldDefence", Stat::ShieldDefence),
    // Archery 431/Long Shot 113/Rapid Fire 413/Snipe 972: `PhysicalAttackRange`
    // → `Stat.PHYSICAL_ATTACK_RANGE` (single-stat `AbstractStatEffect`, all
    // four `<weaponType>BOW</weaponType>`-conditioned — the condition mask is
    // already generic, read off `armor_condition`/`weapon_condition` like
    // every other registry entry). Folded into `recalculate_stats`'
    // `combat.atk_range` line, which previously read the equipped weapon's
    // raw range directly with no stat modifier applied at all.
    ("PhysicalAttackRange", Stat::PhysicalAttackRange),
    // Focus Death 355/Critical Blow 409/Mortal Strike 410/Assassination 432
    // (all `PER`): `FatalBlowRate` → `Stat.BLOW_RATE` (single-stat
    // `AbstractStatEffect`, multiplicative). Folded into
    // `formulas::physical::calc_blow_success`, which previously had no term for it at
    // all — `BLOW_RATE` was identity 1.0 no matter what a caster had learned.
    ("FatalBlowRate", Stat::BlowRate),
    // Higher Mana Gain (285), a learnable passive: `ManaCharge` →
    // `Stat.MANA_CHARGE`, a flat bonus the recharge skills read off their
    // *recipient*. A plain single-stat `AbstractStatEffect`, so the generic
    // registry wiring is all it needs.
    ("ManaCharge", Stat::ManaCharge),
    // Anti Magic (146), M. Def. (147): `ResistDDMagic` →
    // `Stat.MAGIC_SUCCESS_RES` (Interlude's `ResistDDMagic`). One of the
    // [`PERCENT_EFFECTS`], so always `PER`.
    ("MagicalSuccessResistance", Stat::MagicSuccessRes),
    // `PhysicalAbnormalResist` / `MagicalAbnormalResist` — both plain
    // `AbstractStatAddEffect`s over `Stat.ABNORMAL_RESIST_{PHYSICAL,MAGICAL}`,
    // which `Formulas.getAbnormalResist` subtracts from a mesmerizing debuff's
    // base landing chance (G34 S2, `game_loop::stats::basic_property`). No learnable
    // source on this dist — 3 items each — but the consumer exists now, so the
    // registry entry is what makes those items real rather than inert.
    // G34 S4 — `Breath` (Boost Breath 195, Eva's Kiss 1073 + 19 Doom-set item
    // skills), consumed by `game_loop::space::water`'s breath gauge. Note the two
    // modes read very differently against the 60 000 ms base: Eva's Kiss is
    // `PER 400` (×5, five minutes), Boost Breath is `DIFF 180` (+0.18 s).
    // The second looks like a datapack unit slip, but Java computes exactly
    // that, so it is ported as written ([[l2r-port-behaviour-not-intent]]).
    // G34 S4 sub-slice 2 — the skill-damage multipliers. Each is consumed
    // where Java reads it: the two `*SkillPower`s multiply a skill's finished
    // damage, the crit pair replaces the flat 2.0 in `crit_damage_skill`'s
    // physical branch.
    // G34 S4 sub-slice 4 — the mitigation/counter family.
    ("SkillMasteryRate", Stat::SkillMasteryRate),
    // `CubicMastery` → `Stat.MAX_CUBIC`, which `SummonCubic` reads for the
    // number of cubics a player may hold (`skills::cubic::max_cubics`).
    ("CubicMastery", Stat::MaxCubic),
    ("LimitHp", Stat::MaxRecoverableHp),
    ("LimitMp", Stat::MaxRecoverableMp),
    ("WorldChatPoints", Stat::WorldChatPoints),
    // The PvP/PvE balance family — every one an `AbstractStatPercentEffect`,
    // all consumed by `formulas::progression::calculate_pvp_pve_bonus`.
    (
        "PvpPhysicalAttackDamageBonus",
        Stat::PvpPhysicalAttackDamage,
    ),
    (
        "PvpPhysicalAttackDefenceBonus",
        Stat::PvpPhysicalAttackDefence,
    ),
    ("PvpPhysicalSkillDamageBonus", Stat::PvpPhysicalSkillDamage),
    (
        "PvpPhysicalSkillDefenceBonus",
        Stat::PvpPhysicalSkillDefence,
    ),
    ("PvpMagicalSkillDamageBonus", Stat::PvpMagicalSkillDamage),
    ("PvpMagicalSkillDefenceBonus", Stat::PvpMagicalSkillDefence),
    (
        "PvePhysicalAttackDamageBonus",
        Stat::PvePhysicalAttackDamage,
    ),
    (
        "PvePhysicalAttackDefenceBonus",
        Stat::PvePhysicalAttackDefence,
    ),
    ("PvePhysicalSkillDamageBonus", Stat::PvePhysicalSkillDamage),
    (
        "PvePhysicalSkillDefenceBonus",
        Stat::PvePhysicalSkillDefence,
    ),
    ("PveMagicalSkillDamageBonus", Stat::PveMagicalSkillDamage),
    ("PveMagicalSkillDefenceBonus", Stat::PveMagicalSkillDefence),
    (
        "PveRaidPhysicalAttackDefenceBonus",
        Stat::PveRaidPhysicalAttackDefence,
    ),
    (
        "PveRaidPhysicalSkillDefenceBonus",
        Stat::PveRaidPhysicalSkillDefence,
    ),
    (
        "PveRaidMagicalSkillDefenceBonus",
        Stat::PveRaidMagicalSkillDefence,
    ),
    ("LimitCp", Stat::MaxRecoverableCp),
    ("AreaDamage", Stat::DamageZoneVuln),
    ("TransferDamageToSummon", Stat::TransferDamageSummonPercent),
    ("CounterPhysicalSkill", Stat::VengeanceSkillPhysicalDamage),
    // An `AbstractStatAddEffect`; no carrier declares a `<mode>` but `DIFF`.
    ("ReflectMagic", Stat::VengeanceSkillMagicDamage),
    ("HateAttack", Stat::HateAttack),
    ("AutoAttackDamageBonus", Stat::AutoAttackDamageBonus),
    ("AddMaxMagicCriticalRate", Stat::AddMaxMagicCriticalRate),
    // `AbstractStatPercentEffect`s (see [`PERCENT_EFFECTS`]).
    ("BonusDropRate", Stat::BonusDropRate),
    ("BonusDropAmount", Stat::BonusDropAmount),
    ("BonusDropAdena", Stat::BonusDropAdena),
    ("BonusSpoilRate", Stat::BonusSpoilRate),
    ("BonusRaidPoints", Stat::BonusRaidPoints),
    ("FishingExpSpBonus", Stat::FishingExpSpBonus),
    ("RearDamage", Stat::RearDamageRate),
    // `AbstractStatAddEffect`s; neither declares a `<mode>` on this dist.
    ("DamageShieldResist", Stat::ReflectDamagePercentDefense),
    ("RealDamageResist", Stat::RealDamageResist),
    ("EnchantRate", Stat::EnchantRate),
    ("AdditionalPotionHp", Stat::AdditionalPotionHp),
    ("AdditionalPotionMp", Stat::AdditionalPotionMp),
    ("AdditionalPotionCp", Stat::AdditionalPotionCp),
    ("PhysicalSkillPower", Stat::PhysicalSkillPower),
    ("MagicalSkillPower", Stat::MagicalSkillPower),
    // `SkillPowerAdd` — an `AbstractStatAddEffect` over `SKILL_POWER_ADD`.
    ("SkillPowerAdd", Stat::SkillPowerAdd),
    ("PhysicalSkillCriticalRate", Stat::CriticalRateSkill),
    ("Breath", Stat::Breath),
    ("VitalityPointsRate", Stat::VitalityConsumeRate),
    ("VitalityExpRate", Stat::VitalityExpRate),
    // Acrobatics (173), the one learnable source: `SafeFallHeight` →
    // `Stat.FALL`, a plain single-stat `AbstractStatEffect` consumed by
    // `game_loop::space::falling`'s `calc_fall_dam`. It reduces fall *damage*, not
    // the safe height — see [`Stat::Fall`].
    ("SafeFallHeight", Stat::Fall),
    // `WeightLimit` (Weight Limit 150, Quiver of Holding 418, Super Haste 7029)
    // and `WeightPenalty` (Decrease Weight 1257, Master's Blessing 7049).
    ("WeightLimit", Stat::WeightLimit),
    ("WeightPenalty", Stat::WeightPenalty),
    ("PhysicalAbnormalResist", Stat::AbnormalResistPhysical),
    ("MagicalAbnormalResist", Stat::AbnormalResistMagical),
    ("DragonWeaponDefence", Stat::DragonWeaponDefence),
    // `GetDamageLimit` — an `AbstractStatAddEffect` over `DAMAGE_LIMIT`, read
    // by `combat::damage::damage_taken`.
    ("GetDamageLimit", Stat::DamageLimit),
    // `FocusEnergy` — an `AbstractStatAddEffect` over `MAX_MOMENTUM`.
    ("FocusEnergy", Stat::MaxMomentum),
];

/// Java's `AbstractStatPercentEffect` subclasses. Their constructor rejects
/// any `<mode>` but `PER` and defaults to it, and `pump` is always
/// `mergeMul(stat, (amount / 100) + 1)` with `amount` defaulting to 1 — so a
/// registry entry named here is built as `PER` whatever the XML declares.
/// (Two `PvpMagicalSkillDamageBonus` effects on this dist omit `<mode>`, which
/// the ordinary path would read as `DIFF`.)
pub(crate) const PERCENT_EFFECTS: &[&str] = &[
    "AutoAttackDamageBonus",
    "BonusDropAmount",
    "BonusDropAdena",
    "BonusRaidPoints",
    "BonusDropRate",
    "BonusSpoilRate",
    "DragonWeaponDefence",
    "FishingExpSpBonus",
    "HateAttack",
    "ImmobileDamageResist",
    "ImmobileDamageBonus",
    "MagicalSuccessResistance",
    "PveMagicalSkillDefenceBonus",
    "PveMagicalSkillDamageBonus",
    "PvePhysicalAttackDefenceBonus",
    "PvePhysicalSkillDefenceBonus",
    "PvePhysicalAttackDamageBonus",
    "PvePhysicalSkillDamageBonus",
    "PveRaidMagicalSkillDefenceBonus",
    "PveRaidPhysicalAttackDefenceBonus",
    "PveRaidMagicalSkillDamageBonus",
    "PveRaidPhysicalAttackDamageBonus",
    "PveRaidPhysicalSkillDefenceBonus",
    "PvpMagicalSkillDefenceBonus",
    "PveRaidPhysicalSkillDamageBonus",
    "PvpMagicalSkillDamageBonus",
    "PvpPhysicalAttackDefenceBonus",
    "PvpPhysicalSkillDefenceBonus",
    "PvpPhysicalAttackDamageBonus",
    "PvpPhysicalSkillDamageBonus",
    "RearDamage",
    "RealDamageResist",
    "SkillMasteryRate",
    "VitalityPointsRate",
    "VampiricDefence",
    "VitalityExpRate",
];

/// `StatUp`'s `<stat>`: one name or a `,` list, each Java's
/// `Stat.valueOf("STAT_" + name)`. `None` for a name that would throw, which
/// fails the effect.
pub(crate) fn stat_up_stats(names: &str) -> Option<Vec<crate::model::stats::Stat>> {
    use crate::model::stats::Stat;
    names
        .split(',')
        .map(|n| match n {
            "STR" => Some(Stat::StatStr),
            "DEX" => Some(Stat::StatDex),
            "CON" => Some(Stat::StatCon),
            "INT" => Some(Stat::StatInt),
            "WIT" => Some(Stat::StatWit),
            "MEN" => Some(Stat::StatMen),
            "LUC" => Some(Stat::StatLuc),
            "CHA" => Some(Stat::StatCha),
            _ => None,
        })
        .collect()
}
