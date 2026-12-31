use super::super::{effect_magic_type, value_at};
use super::effect::Cx;
use crate::model::movement::Position;
use crate::model::skill;
use crate::model::stats::{BaseStat, Element, Stat, StatModifierType};
use commons::number::ToNumber;
use commons::util::lookup;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);
    let stat_mod = |stat: Stat, amount: f64| cx.stat_mod(stat, amount);

    Some(match xml_name.as_str() {
        "StatByMoveType" => stat_by_move_type(cx),
        "ResistAbnormalByCategory" => resist_abnormal_by_category(cx),
        "ResistDispelByCategory" => {
            let slot = value_at(params, "slot", level).unwrap_or("BUFF");
            param("amount")
                .filter(|_| slot == "BUFF")
                .map(|amount| {
                    cx.fixed_stat_mod(Stat::ResistDispelBuff, StatModifierType::Per, amount, None)
                })
                .into_iter()
                .collect()
        }
        "InstantKillResist" => vec![flat_add(
            cx,
            Stat::InstantKillResist,
            param("amount").unwrap_or(0.0),
        )],
        "EnlargeAbnormalSlot" => enlarge_abnormal_slot(cx),
        "EnlargeSlot" => enlarge_slot(cx),
        // One contribution per element; the fold keeps only the one for the
        // strongest attack element.
        "AttackAttributeAdd" => Element::ALL
            .into_iter()
            .map(|el| {
                cx.fixed_stat_mod(
                    el.attribute_stat(false),
                    StatModifierType::Diff,
                    param("amount").unwrap_or(0.0),
                    Some(crate::model::stats::StatQualifier::StrongestAttackAttribute(el)),
                )
            })
            .collect(),
        "StatBonusSkillCritical" | "StatBonusSpeed" => stat_bonus_ordinal(cx),
        "SkillMastery" => skill_mastery(cx),
        // Always `PER`, whatever `<mode>` says.
        "VampiricDefence" => param("amount")
            .map(|amount| {
                cx.fixed_stat_mod(
                    Stat::AbsorbDamageDefence,
                    StatModifierType::Per,
                    amount,
                    None,
                )
            })
            .into_iter()
            .collect(),
        "MpVampiricAttack" => mp_vampiric_attack(cx),
        // Melee HP absorb is not implemented; the marker keeps the buff from
        // being dropped.
        "VampiricAttack" => vec![skill::effects::SkillEffect::VampiricAttack {
            amount: param("amount").unwrap_or(0.0),
            chance: param("chance").unwrap_or(0.0),
        }],
        "AttackAttribute" | "DefenceAttribute" => attack_defence_attribute(cx),
        "TalismanSlot" => param("slots")
            .map(|n| flat_add(cx, Stat::TalismanSlots, n))
            .into_iter()
            .collect(),
        "CraftRate" => param("amount")
            .map(|n| flat_add(cx, Stat::CraftRate, n))
            .into_iter()
            .collect(),
        "CraftingCritical" => param("amount")
            .map(|n| flat_add(cx, Stat::CraftingCritical, n))
            .into_iter()
            .collect(),
        "AgathionSlot" => param("amount")
            .map(|n| flat_add(cx, Stat::AgathionSlots, n))
            .into_iter()
            .collect(),
        "JewelSlot" => param("amount")
            .map(|n| flat_add(cx, Stat::BroochJewels, n))
            .into_iter()
            .collect(),
        "DamageByAttack" => damage_by_attack(cx),
        "HitNumber" => param("amount")
            .map(|amount| stat_mod(Stat::AttackCountMax, amount))
            .into_iter()
            .collect(),
        // Keyed by `magicType`: it dodges only skills of its own bucket (0 =
        // physical).
        "SkillEvasion" => vec![skill::effects::SkillEffect::SkillEvasion {
            magic_type: cx.int_param("magicType", 0),
            amount: param("amount").unwrap_or(0.0),
        }],
        "SkillTurning" => vec![skill::effects::SkillEffect::SkillTurning {
            chance: param("chance").unwrap_or(100.0).to_i32(),
            static_chance: value_at(params, "staticChance", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        "Speed" => speed(cx),
        "CriticalDamage" => cx.stat_mod_by_mode(Stat::CriticalDamage, Stat::CriticalDamageAdd),
        "DefenceCriticalRate" => {
            cx.stat_mod_by_mode(Stat::DefenceCriticalRate, Stat::DefenceCriticalRateAdd)
        }
        "DefenceCriticalDamage" => {
            cx.stat_mod_by_mode(Stat::DefenceCriticalDamage, Stat::DefenceCriticalDamageAdd)
        }
        "MagicCriticalDamage" => {
            cx.stat_mod_by_mode(Stat::MagicCriticalDamage, Stat::MagicCriticalDamageAdd)
        }
        "DefenceMagicCriticalDamage" => cx.stat_mod_by_mode(
            Stat::DefenceMagicCriticalDamage,
            Stat::DefenceMagicCriticalDamageAdd,
        ),
        "PhysicalSkillCriticalDamage" => cx.stat_mod_by_mode(
            Stat::PhysicalSkillCriticalDamage,
            Stat::PhysicalSkillCriticalDamageAdd,
        ),
        "DefencePhysicalSkillCriticalDamage" => cx.stat_mod_by_mode(
            Stat::DefencePhysicalSkillCriticalDamage,
            Stat::DefencePhysicalSkillCriticalDamageAdd,
        ),
        "DefenceMagicCriticalRate" => cx.stat_mod_by_mode(
            Stat::DefenceMagicCriticalRate,
            Stat::DefenceMagicCriticalRateAdd,
        ),
        "CriticalRatePositionBonus" | "CriticalDamagePosition" => position_bonus(cx),
        "TwoHandedBluntBonus" | "TwoHandedSwordBonus" => two_handed_bonus(cx),
        "NightStatModify" => night_stat_modify(cx),
        // The declared `<mode>` is ignored.
        "MagicMpCost" => vec![skill::effects::SkillEffect::MagicMpCost {
            magic_type: effect_magic_type(params, level),
            amount: value_at(params, "amount", level)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
        }],
        "Reuse" => vec![skill::effects::SkillEffect::Reuse {
            magic_type: effect_magic_type(params, level),
            amount: value_at(params, "amount", level)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
        }],
        "MpConsumePerLevel" => mp_consume_per_level(cx),
        "PhysicalShieldAngleAll" => {
            vec![skill::effects::SkillEffect::PhysicalShieldAngleAll]
        }
        // No modifier of its own: luck is just the buff being present.
        "Lucky" => vec![skill::effects::SkillEffect::Lucky],
        "Crystallize" => vec![skill::effects::SkillEffect::Crystallize {
            grade: cx.parsed("grade").unwrap_or_default(),
        }],
        "ReduceDropPenalty" => reduce_drop_penalty(cx),
        "FocusMomentum" => vec![skill::effects::SkillEffect::FocusMomentum {
            amount: param("amount").unwrap_or(1.0).to_i32(),
            max_charges: param("maxCharges").unwrap_or(0.0).to_i32(),
        }],
        "FocusMaxMomentum" => vec![skill::effects::SkillEffect::FocusMaxMomentum],
        "GetMomentum" => vec![skill::effects::SkillEffect::GetMomentum {
            ticks: cx.int_param("ticks", 0),
        }],
        // Always additive, whatever `<mode>` says.
        "ExpModify" | "SpModify" => vec![cx.fixed_stat_mod(
            if xml_name == "ExpModify" {
                Stat::BonusExp
            } else {
                Stat::BonusSp
            },
            StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        "FocusSouls" => vec![skill::effects::SkillEffect::FocusSouls {
            charge: cx.int_param("charge", 0),
        }],
        "SoulEating" => {
            let mut effects: Vec<_> = param("maxSouls")
                .map(|n| flat_add(cx, Stat::MaxSouls, n))
                .into_iter()
                .collect();
            effects.push(skill::effects::SkillEffect::SoulEating {
                exp_needed: param("expNeeded").unwrap_or(0.0).to_i64(),
            });
            effects
        }
        "ProtectionBlessing" => {
            vec![skill::effects::SkillEffect::ProtectionBlessing]
        }
        "NoblesseBless" => vec![skill::effects::SkillEffect::NoblesseBless],
        // Damage reflect is not implemented; the marker keeps the buff from
        // being dropped.
        "SphericBarrier" => vec![skill::effects::SkillEffect::SphericBarrier {
            amount: param("amount").unwrap_or(0.0),
        }],
        "DamageShield" => vec![skill::effects::SkillEffect::DamageShield {
            amount: param("amount").unwrap_or(0.0),
        }],
        "DamageBlock" => {
            let ty = value_at(params, "type", level);
            vec![skill::effects::SkillEffect::DamageBlock {
                block_hp: ty == Some("BLOCK_HP"),
                block_mp: ty == Some("BLOCK_MP"),
            }]
        }
        // `type` is `NONE`, `PHYSICAL` (the default) or `MAGIC`, not `MAGICAL`.
        // The datapack's `<armorTYpe>` typo is deliberately left without
        // effect.
        "ReflectSkill" => vec![skill::effects::SkillEffect::ReflectSkill {
            magic: value_at(params, "type", level) == Some("MAGIC"),
            amount: param("amount").unwrap_or(0.0),
        }],
        "PolearmSingleTarget" => {
            vec![skill::effects::SkillEffect::PolearmSingleTarget]
        }
        "Passive" => vec![skill::effects::SkillEffect::Passive],
        "PhysicalSkillPower" | "MagicalSkillPower"
            if cx.modifier_mode == StatModifierType::Diff =>
        {
            param("amount")
                .map(|amount| stat_mod(Stat::SkillPowerAdd, amount))
                .into_iter()
                .collect()
        }
        "StatUp" => stat_up(cx),
        "ServitorShare" => servitor_share(cx),
        "SummonPoints" => vec![cx.fixed_stat_mod(
            Stat::MaxSummonPoints,
            StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        "MpShield" => vec![cx.fixed_stat_mod(
            Stat::ManaShieldPercent,
            StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        "TransferDamageToPlayer" => vec![
            cx.fixed_stat_mod(
                Stat::TransferDamageToPlayer,
                StatModifierType::Diff,
                param("amount").unwrap_or(0.0),
                None,
            ),
            skill::effects::SkillEffect::TransferDamageToPlayer,
        ],
        _ => return None,
    })
}

fn flat_add(cx: &Cx<'_>, stat: Stat, amount: f64) -> skill::effects::SkillEffect {
    match cx.stat_mod(stat, amount) {
        skill::effects::SkillEffect::StatModifier(m) => {
            skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
                mode: StatModifierType::Diff,
                ..m
            })
        }
        other => other,
    }
}

/// Always additive: `<mode>` is not consulted.
fn stat_by_move_type(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let stat = value_at(cx.params, "stat", cx.level).and_then(Stat::from_xml);
    let move_type = cx.parsed("type");
    match (stat, move_type, cx.param("value")) {
        (Some(stat), Some(move_type), Some(amount)) => {
            vec![cx.fixed_stat_mod(
                stat,
                StatModifierType::Diff,
                amount,
                Some(crate::model::stats::StatQualifier::MoveType(move_type)),
            )]
        }
        _ => Vec::new(),
    }
}

/// Always `PER` (these effects carry no `<mode>`), and only the `DEBUFF` slot
/// does anything.
fn resist_abnormal_by_category(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let slot = value_at(cx.params, "slot", cx.level).unwrap_or("DEBUFF");
    cx.param("amount")
        .filter(|_| slot == "DEBUFF")
        .map(|amount| {
            cx.fixed_stat_mod(
                Stat::ResistAbnormalDebuff,
                StatModifierType::Per,
                amount,
                None,
            )
        })
        .into_iter()
        .collect()
}

fn enlarge_abnormal_slot(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    value_at(cx.params, "slots", cx.level)
        .and_then(|v| v.parse::<f64>().ok())
        .map_or_default(|slots| {
            vec![skill::effects::SkillEffect::StatModifier(
                skill::effects::StatModifierEffect {
                    stat: Stat::MaxBuffSlots,
                    mode: StatModifierType::Diff,
                    amount: slots,
                    armor_condition: 0,
                    weapon_condition: 0,
                    qualifier: None,
                    two_handed: false,
                    hp_percent: 0,
                },
            )]
        })
}

fn enlarge_slot(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    const TYPES: [(&str, Stat); 5] = [
        ("STORAGE_PRIVATE", Stat::StoragePrivate),
        ("TRADE_SELL", Stat::TradeSell),
        ("TRADE_BUY", Stat::TradeBuy),
        ("RECIPE_DWARVEN", Stat::RecipeDwarven),
        ("RECIPE_COMMON", Stat::RecipeCommon),
    ];
    let stat = value_at(cx.params, "type", cx.level)
        .and_then(|name| lookup(&TYPES, name))
        .unwrap_or(Stat::InventoryNormal);
    cx.param("amount")
        .map(|amount| flat_add(cx, stat, amount))
        .into_iter()
        .collect()
}

/// The amount is a base stat index, not a magnitude, in the order STR, INT,
/// DEX, WIT, CON, MEN, CHA, LUC (default DEX).
fn stat_bonus_ordinal(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let name = value_at(cx.params, "stat", cx.level).unwrap_or("DEX");
    let Some(ordinal) = name.parse().ok().and_then(BaseStat::java_ordinal) else {
        return Vec::new();
    };
    let stat = if cx.xml_name == "StatBonusSpeed" {
        Stat::StatBonusSpeed
    } else {
        Stat::StatBonusSkillCritical
    };
    vec![cx.fixed_stat_mod(stat, StatModifierType::Diff, ordinal.to_f64(), None)]
}

/// Stores the `BaseStat` ordinal, not a magnitude.
fn skill_mastery(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    vec![skill::effects::SkillEffect::StatModifier(
        skill::effects::StatModifierEffect {
            stat: Stat::SkillMastery,
            mode: StatModifierType::Diff,
            // This code's `BaseStat` discriminant, parsed by name; do not copy
            // ordinals from any other ordering.
            amount: f64::from(cx.parsed("stat").unwrap_or(BaseStat::Str).ordinal()),
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        },
    )]
}

/// Pumps two values from one `<amount>`: the percentage / 100, and `amount *
/// chance`, which the chance finalizer divides back out. `chance` defaults to
/// 100.
fn mp_vampiric_attack(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    cx.param("amount").map_or_default(|amount| {
        let chance = cx.param("chance").unwrap_or(100.0);
        vec![
            cx.fixed_stat_mod(
                Stat::AbsorbManaDamagePercent,
                StatModifierType::Diff,
                amount / 100.0,
                None,
            ),
            cx.fixed_stat_mod(
                Stat::MpVampiricSum,
                StatModifierType::Diff,
                amount * chance,
                None,
            ),
        ]
    })
}

fn attack_defence_attribute(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let Some(amount) = cx.param("amount") else {
        return Vec::new();
    };
    let defence = cx.xml_name.as_str() == "DefenceAttribute";
    value_at(cx.params, "attribute", cx.level)
        .unwrap_or("FIRE")
        .split(',')
        .filter_map(|n| n.trim().parse::<Element>().ok())
        .map(|el| flat_add(cx, el.attribute_stat(defence), amount))
        .collect()
}

fn damage_by_attack(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    const TYPES: [(&str, Stat); 4] = [
        ("PK", Stat::PvpDamageTaken),
        ("ENEMY_ALL", Stat::PveDamageTaken),
        ("MOB", Stat::PveDamageTakenMonster),
        ("BOSS", Stat::PveDamageTakenRaid),
    ];
    let name = value_at(cx.params, "type", cx.level);
    let Some(stat) = name.and_then(|name| lookup(&TYPES, name)) else {
        return Vec::new();
    };
    cx.param("amount")
        .map(|n| flat_add(cx, stat, n))
        .into_iter()
        .collect()
}

/// The two fly speeds are not pumped: a rider's flight speed is derived from
/// run speed.
fn speed(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    match cx.param("amount") {
        Some(amount) => [
            Stat::RunSpeed,
            Stat::WalkSpeed,
            Stat::SwimRunSpeed,
            Stat::SwimWalkSpeed,
        ]
        .into_iter()
        .map(|stat| cx.stat_mod(stat, amount))
        .collect(),
        None => Vec::new(),
    }
}

/// Read only by the autoattack branch of the critical damage formula.
fn position_bonus(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let stat = if cx.xml_name == "CriticalRatePositionBonus" {
        Stat::CriticalRate
    } else {
        Stat::CriticalDamage
    };
    let position = cx.parsed("position").unwrap_or(Position::Front);
    cx.param("amount")
        .map(|amount| {
            cx.fixed_stat_mod(
                stat,
                StatModifierType::Per,
                amount,
                Some(crate::model::stats::StatQualifier::Position(position)),
            )
        })
        .into_iter()
        .collect()
}

fn two_handed_bonus(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let (params, level) = (cx.params, cx.level);
    let weapon = if cx.xml_name == "TwoHandedBluntBonus" {
        crate::item_data::kinds::WeaponType::Blunt.mask_bit()
    } else {
        crate::item_data::kinds::WeaponType::Sword.mask_bit()
    };
    let pair = |amount_key: &str, mode_key: &str, per_stat: Stat, diff_stat: Stat| {
        let amount = value_at(params, amount_key, level).and_then(|v| v.parse::<f64>().ok())?;
        if amount == 0.0 {
            return None;
        }
        let (mode, stat) = if value_at(params, mode_key, level) == Some("PER") {
            (StatModifierType::Per, per_stat)
        } else {
            (StatModifierType::Diff, diff_stat)
        };
        Some(skill::effects::SkillEffect::StatModifier(
            skill::effects::StatModifierEffect {
                stat,
                mode,
                amount,
                weapon_condition: weapon,
                two_handed: true,
                hp_percent: 0,
                ..Default::default()
            },
        ))
    };
    [
        pair(
            "pAtkAmount",
            "pAtkMode",
            Stat::PhysicalAttack,
            Stat::PhysicalAttack,
        ),
        pair(
            "mAtkAmount",
            "mAtkMode",
            Stat::MagicalAttack,
            Stat::MagicalAttack,
        ),
        pair(
            "pAtkSpeedAmount",
            "pAtkSpeedMode",
            Stat::PhysicalAttackSpeed,
            Stat::PhysicalAttackSpeed,
        ),
        pair(
            "mAtkSpeedAmount",
            "mAtkSpeedMode",
            Stat::MagicAttackSpeed,
            Stat::MagicAttackSpeed,
        ),
        pair(
            "pAccuracyAmount",
            "pAccuracyMode",
            Stat::AccuracyCombat,
            Stat::AccuracyCombat,
        ),
        pair(
            "mAccuracyAmount",
            "mAccuracyMode",
            Stat::AccuracyMagic,
            Stat::AccuracyMagic,
        ),
        pair(
            "pCritRateAmount",
            "pCritRateMode",
            Stat::CriticalRate,
            Stat::CriticalRate,
        ),
        pair(
            "mCritRateAmount",
            "mCritRateMode",
            Stat::MagicCriticalRate,
            Stat::MagicCriticalRate,
        ),
        pair(
            "pCritDamageAmount",
            "pCritDamageMode",
            Stat::CriticalDamage,
            Stat::CriticalDamageAdd,
        ),
        pair(
            "mCritDamageAmount",
            "mCritDamageMode",
            Stat::MagicCriticalDamage,
            Stat::MagicCriticalDamageAdd,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Night-gated: applied through `game_loop::stats::night_stats`, not the
/// ordinary stat pipeline.
fn night_stat_modify(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    match value_at(cx.params, "stat", cx.level) {
        Some("ACCURACY_COMBAT") => {
            vec![skill::effects::SkillEffect::NightStatModify {
                stat: Stat::AccuracyCombat,
                amount: cx.param("amount").unwrap_or(0.0),
                mode: cx.modifier_mode,
            }]
        }
        _ => Vec::new(),
    }
}

fn mp_consume_per_level(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    match (
        cx.param("power"),
        value_at(cx.params, "ticks", cx.level).and_then(|v| v.parse::<i32>().ok()),
    ) {
        (Some(power), Some(ticks)) if ticks > 0 => {
            vec![skill::effects::SkillEffect::MpConsumePerLevel { power, ticks }]
        }
        _ => Vec::new(),
    }
}

fn reduce_drop_penalty(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    vec![skill::effects::SkillEffect::ReduceDropPenalty {
        exp_mul: cx.param("exp").unwrap_or(0.0) / 100.0 + 1.0,
        death_penalty_mul: cx.param("deathPenalty").unwrap_or(0.0) / 100.0 + 1.0,
        kind: cx.parsed("type").unwrap_or_default(),
    }]
}

fn stat_up(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let names = value_at(cx.params, "stat", cx.level).unwrap_or("STR");
    let stats = super::super::registry::stat_up_stats(names);
    let amount = cx.param("amount").unwrap_or(0.0);
    stats
        .unwrap_or_default()
        .into_iter()
        .map(|stat| cx.fixed_stat_mod(stat, StatModifierType::Diff, amount, None))
        .collect()
}

fn servitor_share(cx: &Cx<'_>) -> Vec<skill::effects::SkillEffect> {
    let mut shares = Vec::new();
    for key in cx.params.keys() {
        let (Some(stat), Some(percent)) = (Stat::from_xml(key), cx.param(key)) else {
            return Vec::new();
        };
        shares.push((stat, percent / 100.0));
    }
    shares.sort_by_key(|&(stat, _)| stat as u32);
    vec![skill::effects::SkillEffect::ServitorShare { shares }]
}
