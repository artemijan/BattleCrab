//! Stat-modifier effects — the `<effect>` names that reduce to one or more
//! `StatModifier`s, plus the shield/reflect stats built the same way.

use super::super::{effect_magic_type, value_at};
use super::effect::Cx;
use crate::model::skill;
use crate::model::stats::{Stat, StatModifierType};

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        mode,
        groups,
        armor_condition,
        weapon_condition,
        values,
        level,
        modifier_mode,
        hp_percent,
    } = cx;
    let _ = (
        mode,
        groups,
        armor_condition,
        weapon_condition,
        values,
        modifier_mode,
        hp_percent,
    );
    let param = |key: &str| cx.param(key);
    let stat_mod = |stat: Stat, amount: f64| cx.stat_mod(stat, amount);
    let flat_add = |stat: Stat, amount: f64| match cx.stat_mod(stat, amount) {
        skill::effects::SkillEffect::StatModifier(m) => {
            skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
                mode: StatModifierType::Diff,
                ..m
            })
        }
        other => other,
    };

    Some(match xml_name.as_str() {
        // `ArmorBonusPhysicalDefence` / `ArmorBonusMagicalDefence`: the stat
        // pump gated on the slot's item (`canPump`); an unknown `<slot>`
        // throws in Java's constructor and the effect does not load.
        "ArmorBonusPhysicalDefence" | "ArmorBonusMagicalDefence" => {
            let magical = xml_name == "ArmorBonusMagicalDefence";
            let Some(slot) = value_at(params, "slot", level)
                .and_then(|s| skill::effects::ArmorBonusSlot::from_xml(s, magical))
            else {
                return Some(Vec::new());
            };
            let stat = if magical {
                Stat::ArmorBonusMagicalDefence
            } else {
                Stat::ArmorBonusPhysicalDefence
            };
            match stat_mod(stat, param("amount").unwrap_or(0.0)) {
                skill::effects::SkillEffect::StatModifier(m) => {
                    vec![skill::effects::SkillEffect::StatModifier(
                        skill::effects::StatModifierEffect {
                            gate: Some(skill::effects::PumpGate::ArmorBonus(slot)),
                            ..m
                        },
                    )]
                }
                other => vec![other],
            }
        }
        // Vital Force (148), Esprit (171), Acrobatic Move (225),
        // Clear Mind (1297): a flat stat bonus that only counts
        // while the creature is in the named locomotion state.
        // Java names its own `<stat>`/`<type>`/`<value>` rather
        // than using the generic `amount`/`mode` pair, and merges
        // into `_moveTypeStats` — always additive, never percent —
        // so `modifier_mode` is deliberately not consulted.
        //
        // Before this arm the effect fell through to
        // `EFFECT_REGISTRY`, wasn't found, and was dropped: Vital
        // Force and Clear Mind carry *only* `StatByMoveType`, so
        // both were passives that did precisely nothing.
        "StatByMoveType" => {
            let stat = value_at(params, "stat", level).and_then(Stat::from_xml);
            let move_type =
                value_at(params, "type", level).and_then(crate::model::stats::MoveType::from_xml);
            match (stat, move_type, param("value")) {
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
        // Guts (139) / Touch of Life (341) / Touch of Death (342):
        // a multiplier on how likely an incoming *debuff* is to
        // land. Java `mergeMul(RESIST_ABNORMAL_DEBUFF,
        // 1 + amount/100)` — which is exactly what `Per` mode does
        // here — so the mode is forced rather than read from the
        // XML (these effects carry no `<mode>`, which would default
        // to DIFF and silently mean something else entirely).
        //
        // Java's handler switches on `<slot>` and only implements
        // DEBUFF ("only this one is in use it seems"); a different
        // slot pumps nothing, so it is skipped here too.
        "ResistAbnormalByCategory" => {
            let slot = value_at(params, "slot", level).unwrap_or("DEBUFF");
            param("amount")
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
        // Ultimate Defense (110) / Ultimate Evasion (111): the same
        // shape for resisting *dispel*. Java only implements the
        // BUFF slot.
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
        // `EnlargeAbnormalSlot` reads `<slots>`, not the
        // `<amount>` the generic registry expects, so it needs
        // its own arm to become a stat modifier.
        "EnlargeAbnormalSlot" => value_at(params, "slots", level)
            .and_then(|v| v.parse::<f64>().ok())
            .map(|slots| {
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
                        gate: None,
                    },
                )]
            })
            .unwrap_or_default(),
        // Expand Inventory/Warehouse/Trade/Common Craft/Dwarven
        // Craft (1368-1372, the craftsman-guild storage passives):
        // Java `EnlargeSlot extends AbstractStatEffect` reads
        // `amount` + a `type` string picking one of 6 `Stat`s; an
        // absent `type` (Expand Inventory) defaults to
        // INVENTORY_NORMAL. Expand Trade carries two effect blocks
        // per level, one TRADE_BUY one TRADE_SELL. The 1-name-1-stat
        // `EFFECT_REGISTRY` can't express the type-selected stat, so
        // without this arm the effect fell through and these
        // passives did nothing.
        "EnlargeSlot" => {
            let stat = match value_at(params, "type", level) {
                Some("STORAGE_PRIVATE") => Stat::StoragePrivate,
                Some("TRADE_SELL") => Stat::TradeSell,
                Some("TRADE_BUY") => Stat::TradeBuy,
                Some("RECIPE_DWARVEN") => Stat::RecipeDwarven,
                Some("RECIPE_COMMON") => Stat::RecipeCommon,
                _ => Stat::InventoryNormal,
            };
            param("amount")
                .map(|amount| stat_mod(stat, amount))
                .into_iter()
                .collect()
        }
        // `SkillMastery` stores the **BaseStat ordinal**, not a
        // magnitude — `calcSkillMastery` reads it back through
        // `BaseStat.values()[val]` to pick which stat's bonus
        // drives the proc chance.
        "SkillMastery" => vec![skill::effects::SkillEffect::StatModifier(
            skill::effects::StatModifierEffect {
                stat: Stat::SkillMastery,
                mode: StatModifierType::Diff,
                // The **Rust** discriminant, parsed by name — see
                // `BaseStat::from_name` for why the Java ordinal
                // must not be copied across.
                amount: value_at(params, "stat", level)
                    .and_then(crate::model::stats::BaseStat::from_name)
                    .unwrap_or(crate::model::stats::BaseStat::Str)
                    .ordinal() as f64,
                armor_condition: 0,
                weapon_condition: 0,
                qualifier: None,
                two_handed: false,
                hp_percent: 0,
                gate: None,
            },
        )],
        // `MpVampiricAttack` pumps **two** values from one
        // `<amount>`: the percentage (÷100) and a `sum`
        // (`amount × chance`, default chance 30 — "Classic:
        // 30% chance" in Java's own comment) that the chance
        // finalizer divides back out.
        // `VampiricDefence` is an `AbstractStatPercentEffect`,
        // so it merges as `mergeMul(stat, (amount/100)+1)`
        // **regardless of any declared `<mode>`** — hence an
        // explicit `Per` here rather than the registry path,
        // which would honour the (absent) mode and read `Diff`.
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
        "MpVampiricAttack" => param("amount")
            .map(|amount| {
                let chance = param("chance").unwrap_or(30.0);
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
            .unwrap_or_default(),
        // Vampiric Rage (1268): Java `VampiricAttack` grants a chance
        // to absorb a % of melee damage as HP. The melee-absorb path
        // isn't modeled, so carry an icon-only marker rather than
        // dropping the buff.
        "VampiricAttack" => vec![skill::effects::SkillEffect::VampiricAttack {
            amount: param("amount").unwrap_or(0.0),
            chance: param("chance").unwrap_or(0.0),
        }],
        // The elemental attribute pair (PLAN_G19_ATTRIBUTES.md):
        // one flat StatModifier per element named in the
        // (comma-separable) `attribute` param, default FIRE —
        // Java's `Stat.valueOf(attribute + "_POWER"/"_RES")`.
        "AttackAttribute" | "DefenceAttribute" => {
            let Some(amount) = param("amount") else {
                return Some(Vec::new());
            };
            let defence = xml_name.as_str() == "DefenceAttribute";
            value_at(params, "attribute", level)
                .unwrap_or("FIRE")
                .split(',')
                .filter_map(|n| crate::model::stats::Element::from_xml(n.trim()))
                .map(|el| stat_mod(el.attribute_stat(defence), amount))
                .collect()
        }
        // The equipment-slot counters: `AgathionSlot` and `JewelSlot` are
        // `AbstractStatAddEffect`s, which add whatever `<mode>` says;
        // `TalismanSlot` adds its `slots` to a counter. The bracelet and
        // brooch item skills carry them.
        "TalismanSlot" => param("slots")
            .map(|n| flat_add(Stat::TalismanSlots, n))
            .into_iter()
            .collect(),
        "AgathionSlot" => param("amount")
            .map(|n| flat_add(Stat::AgathionSlots, n))
            .into_iter()
            .collect(),
        "JewelSlot" => param("amount")
            .map(|n| flat_add(Stat::BroochJewels, n))
            .into_iter()
            .collect(),
        // `DamageByAttack` adds its `amount` to the damage-taken stat its
        // `type` names; `NONE` (the default) pumps nothing.
        "DamageByAttack" => {
            let stat = match value_at(params, "type", level) {
                Some("PK") => Stat::PvpDamageTaken,
                Some("ENEMY_ALL") => Stat::PveDamageTaken,
                Some("MOB") => Stat::PveDamageTakenMonster,
                Some("BOSS") => Stat::PveDamageTakenRaid,
                _ => return Some(Vec::new()),
            };
            param("amount")
                .map(|n| flat_add(stat, n))
                .into_iter()
                .collect()
        }
        // Polearm Mastery 216: `HitNumber` is a plain
        // AbstractStatEffect over ATTACK_COUNT_MAX (amount 5).
        "HitNumber" => param("amount")
            .map(|amount| stat_mod(Stat::AttackCountMax, amount))
            .into_iter()
            .collect(),
        // G34 S3 — flag-only effects. Each maps to one
        // `effect_flag` bit; see `Skill::effect_flags`.
        // `SkillEvasion` is *not* a plain stat: Java keys it by
        // `magicType` in a separate map, so a skill-dodge buff
        // dodges only its own bucket (0 = physical skills).
        "SkillEvasion" => vec![skill::effects::SkillEffect::SkillEvasion {
            magic_type: cx.int_param("magicType", 0),
            amount: param("amount").unwrap_or(0.0),
        }],
        "SkillTurning" => vec![skill::effects::SkillEffect::SkillTurning {
            chance: param("chance").unwrap_or(100.0) as i32,
            static_chance: value_at(params, "staticChance", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        }],
        // `Speed` pumps four move-speed stats at once (Java
        // `Speed.pump`); the 1-name→1-stat `EFFECT_REGISTRY` can't
        // express that, so expand it here. Without this, movement
        // buffs (Wind Walk, Agility) loaded with an empty effect
        // list and did nothing — server or client.
        // `Speed.pump` merges the amount onto **six** speed
        // stats: RUN/WALK, SWIM_RUN/SWIM_WALK and
        // FLY_RUN/FLY_WALK. The two fly stats are dropped here
        // and the drop is inert: nothing on this port reads
        // `FLY_RUN_SPEED`, because `UserInfo` derives a rider's
        // flight speed from the *run* speed
        // (`isFlying() ? runSpd : 0`, Java's own shape) — so a
        // Speed buff already reaches a wyvern rider through the
        // stat that is modelled.
        //
        // The handler's `weaponType` gate (`ConditionUsingItemType`)
        // is not dropped: it rides `weapon_condition` on the
        // effect, which `stat_mod` copies and
        // `conditioned_passive_buffs` filters on.
        "Speed" => match param("amount") {
            Some(amount) => [
                Stat::RunSpeed,
                Stat::WalkSpeed,
                Stat::SwimRunSpeed,
                Stat::SwimWalkSpeed,
            ]
            .into_iter()
            .map(|stat| stat_mod(stat, amount))
            .collect(),
            None => Vec::new(),
        },
        // Death Whisper (1242) & co.: Java `CriticalDamage extends
        // AbstractStatEffect(params, CRITICAL_DAMAGE, CRITICAL_DAMAGE_ADD)`
        // — a two-stat effect that pumps the multiplicative
        // `CRITICAL_DAMAGE` in `PER` mode and the additive
        // `CRITICAL_DAMAGE_ADD` in `DIFF` mode. The 1-name→1-stat
        // `EFFECT_REGISTRY` can't express that, so pick the stat by
        // mode here (like `Speed`). Without this the effect fell
        // through, produced no modifier, and the buff was dropped
        // whole (community-board "Death Whisper doesn't apply").
        // The `AbstractStatEffect` crit-damage family: one handler,
        // two stats, picked by mode (PER → the multiplier, DIFF →
        // the flat add). Every one of these was parsed *before* this
        // slice and pumped a stat that nothing read — see
        // `formulas::crit_damage_multiplier`.
        "CriticalDamage" => cx.stat_mod_by_mode(Stat::CriticalDamage, Stat::CriticalDamageAdd),
        "DefenceCriticalRate" => {
            cx.stat_mod_by_mode(Stat::DefenceCriticalRate, Stat::DefenceCriticalRateAdd)
        }
        "DefenceCriticalDamage" => {
            cx.stat_mod_by_mode(Stat::DefenceCriticalDamage, Stat::DefenceCriticalDamageAdd)
        }
        // Prophecy of Wind (1357), Victories of Pa'agrio (1414). The
        // `_ADD` halves are read by `calcCritDamageAdd`, which Salvation's
        // `calcMagicDam` and `PhysicalDamage` add to a critical hit.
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
        "DefencePhysicalSkillCriticalRate" => cx.stat_mod_by_mode(
            Stat::DefencePhysicalSkillCriticalRate,
            Stat::DefencePhysicalSkillCriticalRateAdd,
        ),
        // Built with `negativePercent`: a `PER` amount is negated, so the
        // datapack's positive percent is a defence that lowers the multiplier.
        "AreaOfEffectDamageDefence" => param("amount")
            .map(|amount| {
                if modifier_mode == StatModifierType::Per {
                    stat_mod(Stat::AreaOfEffectDamageDefence, -amount)
                } else {
                    stat_mod(Stat::AreaOfEffectDamageDefenceAdd, amount)
                }
            })
            .into_iter()
            .collect(),
        // Essence's `AbstractStatAddEffect`s: always a flat add, whatever the
        // `<mode>`.
        "WeaponBonusPhysicalAttack"
        | "WeaponBonusMagicalAttack"
        | "StaticSpeed"
        | "StaticPhysicalAttackSpeed"
        | "StaticMagicalAttackSpeed" => {
            let stat = match xml_name.as_str() {
                "WeaponBonusPhysicalAttack" => Stat::WeaponBonusPhysicalAttack,
                "WeaponBonusMagicalAttack" => Stat::WeaponBonusMagicAttack,
                "StaticSpeed" => Stat::StaticSpeed,
                "StaticPhysicalAttackSpeed" => Stat::StaticPhysicalAttackSpeed,
                _ => Stat::StaticMagicalAttackSpeed,
            };
            param("amount")
                .map(|n| flat_add(stat, n))
                .into_iter()
                .collect()
        }
        "DefenceMagicCriticalRate" => cx.stat_mod_by_mode(
            Stat::DefenceMagicCriticalRate,
            Stat::DefenceMagicCriticalRateAdd,
        ),
        // Focus Death (355), Focus Power (357): a crit-damage
        // multiplier that applies only from a given attack
        // position. Java merges `(amount/100)+1` multiplicatively
        // into `_positionTypeStats` — a different map, merge and
        // identity from the move-type one, so the qualifier routes
        // it accordingly. Read only by the *autoattack* branch of
        // `calcCritDamage`, matching Java.
        // `CriticalRatePositionBonus` (Focus Chance 356) — the
        // crit-*rate* twin of `CriticalDamagePosition`, and the
        // only skill on this dist that declares all three
        // positions at once (−30 front, +30 side, +60 back).
        "CriticalRatePositionBonus" | "CriticalDamagePosition" => {
            let stat = if xml_name == "CriticalRatePositionBonus" {
                Stat::CriticalRate
            } else {
                Stat::CriticalDamage
            };
            let position = match value_at(params, "position", level) {
                // Java `params.getEnum("position", Position.class, Position.FRONT)`.
                Some("BACK") => crate::model::movement::Position::Back,
                Some("SIDE") => crate::model::movement::Position::Side,
                _ => crate::model::movement::Position::Front,
            };
            param("amount")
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
        // Rage 94, Frenzy 176, Two-handed Weapon Mastery 293.
        // Java's handler carries eleven stat/mode pairs; the only
        // ones any reachable skill sets are `pAtk` and
        // `pAccuracy`, so those two are read and the rest keep
        // their zero default (the same
        // scope-to-what-the-dist-reaches call `TriggerSkillByDamageDealt`
        // made).
        //
        // Two conditions, both from Java's static fields:
        // `ConditionUsingItemType(BLUNT|SWORD)` — expressed through
        // the existing `weapon_condition` mask — and
        // `ConditionUsingSlotType(SLOT_LR_HAND)`, the new
        // `two_handed` axis.
        "TwoHandedBluntBonus" | "TwoHandedSwordBonus" => {
            let weapon = if xml_name == "TwoHandedBluntBonus" {
                crate::data::item_data::kinds::WeaponType::Blunt.mask_bit()
            } else {
                crate::data::item_data::kinds::WeaponType::Sword.mask_bit()
            };
            // Each `<x>Amount` / `<x>Mode` pair of the handler, in its pump
            // order. `pCritDamage` / `mCritDamage` pick their stat by mode
            // (`*_ADD` for DIFF), and `speed` is Java's `MOVE_SPEED`, which
            // the port spreads over the four movement stats like `Speed`.
            let pairs: [(&str, &str, &[Stat], &[Stat]); 13] = [
                (
                    "pAtkAmount",
                    "pAtkMode",
                    &[Stat::PhysicalAttack],
                    &[Stat::PhysicalAttack],
                ),
                (
                    "mAtkAmount",
                    "mAtkMode",
                    &[Stat::MagicalAttack],
                    &[Stat::MagicalAttack],
                ),
                (
                    "pAtkSpeedAmount",
                    "pAtkSpeedMode",
                    &[Stat::PhysicalAttackSpeed],
                    &[Stat::PhysicalAttackSpeed],
                ),
                (
                    "mAtkSpeedAmount",
                    "mAtkSpeedMode",
                    &[Stat::MagicAttackSpeed],
                    &[Stat::MagicAttackSpeed],
                ),
                (
                    "pAccuracyAmount",
                    "pAccuracyMode",
                    &[Stat::AccuracyCombat],
                    &[Stat::AccuracyCombat],
                ),
                (
                    "mAccuracyAmount",
                    "mAccuracyMode",
                    &[Stat::AccuracyMagic],
                    &[Stat::AccuracyMagic],
                ),
                (
                    "pCritRateAmount",
                    "pCritRateMode",
                    &[Stat::CriticalRate],
                    &[Stat::CriticalRate],
                ),
                (
                    "mCritRateAmount",
                    "mCritRateMode",
                    &[Stat::MagicCriticalRate],
                    &[Stat::MagicCriticalRate],
                ),
                (
                    "pCritDamageAmount",
                    "pCritDamageMode",
                    &[Stat::CriticalDamageAdd],
                    &[Stat::CriticalDamage],
                ),
                (
                    "mCritDamageAmount",
                    "mCritDamageMode",
                    &[Stat::MagicCriticalDamageAdd],
                    &[Stat::MagicCriticalDamage],
                ),
                (
                    "speedAmount",
                    "speedMode",
                    &[
                        Stat::RunSpeed,
                        Stat::WalkSpeed,
                        Stat::SwimRunSpeed,
                        Stat::SwimWalkSpeed,
                    ],
                    &[
                        Stat::RunSpeed,
                        Stat::WalkSpeed,
                        Stat::SwimRunSpeed,
                        Stat::SwimWalkSpeed,
                    ],
                ),
                (
                    "PhysicalAttackRange",
                    "PhysicalAttackRangeMode",
                    &[Stat::PhysicalAttackRange],
                    &[Stat::PhysicalAttackRange],
                ),
                (
                    "SkillBonusRange",
                    "SkillBonusRangeMode",
                    &[Stat::MagicAttackRange],
                    &[Stat::MagicAttackRange],
                ),
            ];
            let mut out = Vec::new();
            for (amount_key, mode_key, diff_stats, per_stats) in pairs {
                let Some(amount) =
                    value_at(params, amount_key, level).and_then(|v| v.parse::<f64>().ok())
                else {
                    continue;
                };
                if amount == 0.0 {
                    continue;
                }
                let (mode, stats) = if value_at(params, mode_key, level) == Some("PER") {
                    (StatModifierType::Per, per_stats)
                } else {
                    (StatModifierType::Diff, diff_stats)
                };
                for &stat in stats {
                    out.push(skill::effects::SkillEffect::StatModifier(
                        skill::effects::StatModifierEffect {
                            stat,
                            mode,
                            amount,
                            weapon_condition: weapon,
                            two_handed: true,
                            hp_percent: 0,
                            ..Default::default()
                        },
                    ));
                }
            }
            out
        }
        // Unlike every other stat effect, this one names its
        // target with Java's **`Stat` enum name** in a `<stat>`
        // child rather than through the effect name, so it
        // needs its own lookup. `ACCURACY_COMBAT` is the only
        // one on this dist (Shadow Sense 294); an unknown name
        // yields no effect and is recorded as a gap.
        //
        // The grant is night-gated and lands through
        // `game_loop::stats::night_stats`, not the ordinary stat
        // pipeline — see the variant's docs.
        "NightStatModify" => match value_at(params, "stat", level) {
            Some("ACCURACY_COMBAT") => {
                vec![skill::effects::SkillEffect::NightStatModify {
                    stat: Stat::AccuracyCombat,
                    amount: param("amount").unwrap_or(0.0),
                    mode: modifier_mode,
                }]
            }
            _ => Vec::new(),
        },
        // `MagicMpCost` / `Reuse` — a percentage on one
        // `magicType` bucket. Java's handlers read `magicType`
        // (default 0 = physical) and `amount`; the `<mode>PER`
        // that every carrier also declares is decorative, the
        // handlers never read it. `amount` can be per level
        // (Clarity 1397, Quick Recovery 164), hence `value_at`.
        //
        // A missing/unparsable `amount` yields a factor of 1
        // downstream rather than dropping the buff — `Holy
        // Squad` (615) really does carry `0` for its first two
        // levels.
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
        // Fighter-class toggle upkeep (Accuracy 256, Guard Stance
        // 288, War Frenzy 424, Super Haste 7029, …): without this
        // arm the effect fell through to `EFFECT_REGISTRY`, wasn't
        // found, and the toggle's *stat* half (parsed separately,
        // below) landed as a free buff with no MP cost at all.
        "MpConsumePerLevel" => {
            match (
                param("power"),
                value_at(params, "ticks", level).and_then(|v| v.parse::<i32>().ok()),
            ) {
                (Some(power), Some(ticks)) if ticks > 0 => {
                    vec![skill::effects::SkillEffect::MpConsumePerLevel { power, ticks }]
                }
                _ => Vec::new(),
            }
        }
        "PhysicalShieldAngleAll" => {
            vec![skill::effects::SkillEffect::PhysicalShieldAngleAll]
        }
        // `Lucky` (194) is an **empty effect** in Java — its
        // handler has only a `canStart` guard. The mechanic
        // lives in `Player.isLucky()`, which asks whether the
        // *buff* is present, so all this has to do is land.
        "Lucky" => vec![skill::effects::SkillEffect::Lucky],
        "ReduceDropPenalty" => {
            use crate::model::skill::ReduceDropKind;
            vec![skill::effects::SkillEffect::ReduceDropPenalty {
                // Java `mergeMul(stat, amount/100 + 1)`.
                exp_mul: param("exp").unwrap_or(0.0) / 100.0 + 1.0,
                kind: match value_at(params, "type", level) {
                    Some("PK") => ReduceDropKind::Pk,
                    Some("RAID") => ReduceDropKind::Raid,
                    _ => ReduceDropKind::Mob,
                },
            }]
        }
        // Sonic Focus (8), Focus Force (50), Sonic Rage (345), …:
        // without this arm the effect fell through to
        // `EFFECT_REGISTRY`, wasn't found, and the "build Force"
        // toggle/skill did nothing.
        "FocusMomentum" => vec![skill::effects::SkillEffect::FocusMomentum {
            amount: param("amount").unwrap_or(1.0) as i32,
            max_charges: param("maxCharges").unwrap_or(0.0) as i32,
        }],
        "FocusMaxMomentum" => vec![skill::effects::SkillEffect::FocusMaxMomentum],
        "GetMomentum" => vec![skill::effects::SkillEffect::GetMomentum {
            ticks: cx.int_param("ticks", 0),
        }],
        "ModifyDeathPoints"
        | "ModifyLightPoints"
        | "ModifyLightPointsMax"
        | "ModifyWolfPoints"
        | "ModifyWolfPointsMax"
        | "ModifyBeastPoints"
        | "ModifyAssassinationPoints"
        | "ModifyAssassinationPointsMax" => {
            use skill::condition::PointPool;
            let name = cx.xml_name.as_str();
            let max = name.ends_with("Max");
            let (pool, scale) = match name.trim_end_matches("Max") {
                "ModifyDeathPoints" => (PointPool::Death, 1),
                "ModifyLightPoints" => (PointPool::Light, 1),
                "ModifyWolfPoints" => (PointPool::Wolf, 1),
                "ModifyBeastPoints" => (PointPool::Beast, 1),
                _ => (PointPool::Assassination, 10000),
            };
            vec![skill::effects::SkillEffect::ModifyClassPoints {
                pool,
                amount: cx.int_param("amount", 0) * scale,
                max,
            }]
        }
        // Two-stat `AbstractStatEffect`s. `DefenceIgnoreRemoval` passes
        // `negativePercent`, so a `PER` amount lands negated.
        "DefenceIgnoreRemoval" => {
            let sign = if cx.modifier_mode == StatModifierType::Per {
                -1.0
            } else {
                1.0
            };
            let stat = if cx.modifier_mode == StatModifierType::Per {
                Stat::DefenceIgnoreRemoval
            } else {
                Stat::DefenceIgnoreRemovalAdd
            };
            param("amount")
                .map(|amount| cx.stat_mod(stat, amount * sign))
                .into_iter()
                .collect()
        }
        // `AbstractStatEffect`s over the `<type>` element's stat; `getEnum`
        // throws on a missing or unknown one and the effect doesn't load.
        "ElementalSpiritAttack" | "ElementalSpiritDefense" => {
            let element = value_at(params, "type", level)
                .and_then(crate::data::elemental_spirit_data::element_from_xml);
            let stat = element.and_then(if xml_name == "ElementalSpiritAttack" {
                Stat::spirit_attack
            } else {
                Stat::spirit_defense
            });
            match (stat, param("amount")) {
                (Some(stat), Some(amount)) => vec![stat_mod(stat, amount)],
                _ => Vec::new(),
            }
        }
        "ShieldDefenceIgnoreRemoval" => cx.stat_mod_by_mode(
            Stat::ShieldDefenceIgnoreRemoval,
            Stat::ShieldDefenceIgnoreRemovalAdd,
        ),
        // `AbstractStatAddEffect`: always additive, whatever `<mode>` says.
        "ModifyBeastPointsMax" => vec![cx.fixed_stat_mod(
            Stat::BeastPointsAdd,
            crate::model::stats::StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        // `MagicLampExpRate.pump` overrides its percent parent: three adds,
        // whatever `<mode>` says.
        "MagicLampExpRate" => {
            let amount = param("amount").unwrap_or(0.0);
            [
                (Stat::MagicLampExpRate, amount),
                (Stat::LampBonusExp, amount),
                (Stat::LampBonusBuffsCount, 1.0),
            ]
            .into_iter()
            .map(|(stat, amount)| {
                cx.fixed_stat_mod(
                    stat,
                    crate::model::stats::StatModifierType::Diff,
                    amount,
                    None,
                )
            })
            .collect()
        }
        // `AbstractStatAddEffect`s: always additive, whatever `<mode>` says
        // (47 `ExpModify` effects declare one, 10 of them `PER`).
        // `ExpModify`/`SpModify` also take `minLevel`/`maxLevel`, which no
        // effect on this dist sets.
        // `ExpModify.pump` also keeps the tooltip's books: an active skill adds
        // its amount to `ACTIVE_BONUS_EXP` and one to `BONUS_EXP_BUFFS`, any other
        // skill one to `BONUS_EXP_PASSIVES`.
        "ExpModify" => {
            let amount = param("amount").unwrap_or(0.0);
            let active = matches!(
                value_at(cx.values, "operateType", cx.level),
                Some(
                    "A1" | "A2"
                        | "A3"
                        | "A4"
                        | "A5"
                        | "A6"
                        | "CA1"
                        | "CA5"
                        | "DA1"
                        | "DA2"
                        | "DA4"
                        | "DA5"
                        | "DA6"
                )
            );
            let diff = crate::model::stats::StatModifierType::Diff;
            let mut rows = vec![(Stat::BonusExp, amount)];
            if active {
                rows.push((Stat::ActiveBonusExp, amount));
                rows.push((Stat::BonusExpBuffs, 1.0));
            } else {
                rows.push((Stat::BonusExpPassives, 1.0));
            }
            rows.into_iter()
                .map(|(stat, amount)| cx.fixed_stat_mod(stat, diff, amount, None))
                .collect()
        }
        "SpModify"
        | "ExpModifyPet"
        | "EnchantRate"
        | "AdditionalPotionHp"
        | "AdditionalPotionHpPer"
        | "AdditionalPotionMp"
        | "AdditionalPotionCp"
        | "AdditionalPotionMpPer"
        | "AdditionalPotionCpPer"
        | "ElixirUsageLimit" => vec![cx.fixed_stat_mod(
            match xml_name.as_str() {
                "SpModify" => Stat::BonusSp,
                "EnchantRate" => Stat::EnchantRate,
                "ExpModifyPet" => Stat::BonusExpPet,
                "AdditionalPotionHp" => Stat::AdditionalPotionHp,
                "AdditionalPotionMp" => Stat::AdditionalPotionMp,
                "AdditionalPotionCp" => Stat::AdditionalPotionCp,
                "AdditionalPotionMpPer" => Stat::AdditionalPotionMpPer,
                "AdditionalPotionCpPer" => Stat::AdditionalPotionCpPer,
                "ElixirUsageLimit" => Stat::ElixirUsageLimit,
                _ => Stat::AdditionalPotionHpPer,
            },
            crate::model::stats::StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        // The `StatAddFor*` family: `mergeAdd(stat, amount)` behind the
        // effect's own test, carried as a `PumpGate`. `ForLevel` and
        // `ForStat` refuse any `<mode>` but DIFF, and `getEnum` throws on an
        // unknown stat; either way the effect doesn't load.
        // Every param is `Stat.valueOf(name)` → percent; an unknown stat
        // throws and the effect doesn't load.
        "ServitorShare" => {
            let mut shares = Vec::new();
            for key in params.keys() {
                let (Some(stat), Some(percent)) = (Stat::from_xml(key), param(key)) else {
                    return Some(Vec::new());
                };
                shares.push((stat, percent / 100.0));
            }
            shares.sort_by_key(|&(stat, _)| stat as u32);
            vec![skill::effects::SkillEffect::ServitorShare { shares }]
        }
        "StatAddForLevel" | "StatAddForMp" | "StatAddForStat" => {
            let diff = xml_name == "StatAddForMp"
                || value_at(params, "mode", level).is_none_or(|m| m == "DIFF");
            let stat_named = |key: &str| value_at(params, key, level).and_then(Stat::from_xml);
            let gated = |stat: Stat, amount: f64, gate| {
                skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
                    gate: Some(gate),
                    ..match cx.fixed_stat_mod(stat, StatModifierType::Diff, amount, None) {
                        skill::effects::SkillEffect::StatModifier(m) => m,
                        _ => unreachable!("fixed_stat_mod builds a StatModifier"),
                    }
                })
            };
            let list = |key: &str| -> Vec<i32> {
                value_at(params, key, level)
                    .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect())
                    .unwrap_or_default()
            };
            match xml_name.as_str() {
                _ if !diff => Vec::new(),
                // `<level>` and `<amount>` are parallel lists: one gated
                // contribution per level.
                "StatAddForLevel" => match stat_named("stat") {
                    Some(stat) => list("level")
                        .into_iter()
                        .zip(list("amount"))
                        .map(|(l, amount)| {
                            gated(stat, f64::from(amount), skill::effects::PumpGate::Level(l))
                        })
                        .collect(),
                    None => Vec::new(),
                },
                "StatAddForMp" => match stat_named("stat") {
                    Some(stat) => vec![gated(
                        stat,
                        param("amount").unwrap_or(0.0),
                        skill::effects::PumpGate::MaxMp(cx.int_param("mp", 0)),
                    )],
                    None => Vec::new(),
                },
                _ => match (stat_named("stat"), stat_named("addStat")) {
                    (Some(stat), Some(add_stat)) => vec![gated(
                        add_stat,
                        param("amount").unwrap_or(0.0),
                        skill::effects::PumpGate::StatRange {
                            stat,
                            min: cx.int_param("min", 0),
                            max: cx.int_param("max", i32::MAX),
                        },
                    )],
                    _ => Vec::new(),
                },
            }
        }
        // `StatUp.pump`: `mergeAdd(STAT_<stat>, amount)` for each listed
        // stat, whatever the `<mode>`; an unknown name fails `Stat.valueOf`.
        "StatUp" => {
            let names = value_at(params, "stat", level).unwrap_or("STR");
            let stats = super::super::stat_up_stats(names);
            let amount = param("amount").unwrap_or(0.0);
            stats
                .unwrap_or_default()
                .into_iter()
                .map(|stat| {
                    cx.fixed_stat_mod(
                        stat,
                        crate::model::stats::StatModifierType::Diff,
                        amount,
                        None,
                    )
                })
                .collect()
        }
        "MpShield" => vec![cx.fixed_stat_mod(
            Stat::ManaShieldPercent,
            crate::model::stats::StatModifierType::Diff,
            param("amount").unwrap_or(0.0),
            None,
        )],
        "TransferDamageToPlayer" => vec![
            cx.fixed_stat_mod(
                Stat::TransferDamageToPlayer,
                crate::model::stats::StatModifierType::Diff,
                param("amount").unwrap_or(0.0),
                None,
            ),
            skill::effects::SkillEffect::TransferDamageToPlayer,
        ],
        // Java's constructor reads both ids with `getInt` and no default, so
        // an effect without them fails to load (Master of Combat 430's empty
        // level-3 one).
        "ReplaceSkillBySkill" => match (
            value_at(cx.params, "existingSkillId", cx.level).and_then(|v| v.parse().ok()),
            value_at(cx.params, "replacementSkillId", cx.level).and_then(|v| v.parse().ok()),
        ) {
            (Some(existing_id), Some(replacement_id)) => {
                vec![skill::effects::SkillEffect::ReplaceSkillBySkill {
                    existing_id,
                    existing_level: cx.int_param("existingSkillLevel", -1),
                    replacement_id,
                    replacement_level: cx.int_param("replacementSkillLevel", -1),
                }]
            }
            _ => Vec::new(),
        },
        "FocusSouls" => vec![skill::effects::SkillEffect::FocusSouls {
            charge: cx.int_param("charge", 0),
            kind: skill::SoulType::from_xml(value_at(cx.params, "type", cx.level)),
        }],
        // `pump` merges `maxSouls` into `MAX_SOULS`; the marker keeps the
        // `ON_PLAYABLE_EXP_CHANGED` listener's threshold.
        "SoulEating" => {
            let mut effects: Vec<_> = param("maxSouls")
                .map(|n| flat_add(Stat::MaxSouls, n))
                .into_iter()
                .collect();
            effects.push(skill::effects::SkillEffect::SoulEating {
                kind: skill::SoulType::from_xml(value_at(cx.params, "type", cx.level)),
                exp_needed: param("expNeeded").unwrap_or(0.0) as i64,
            });
            effects
        }
        // Blessing of Protection (5182): PK-damage immunity
        // (`pvp::protection_blessing_blocks`). No stat
        // modifier, so it would otherwise fall through to an empty
        // effect list and never land as a buff — carry a marker so
        // `apply_skill_effects` still creates the icon-only timed buff.
        "ProtectionBlessing" => {
            vec![skill::effects::SkillEffect::ProtectionBlessing]
        }
        // Noblesse Blessing (1323): no params, no stat modifier —
        // the whole mechanic is the `NOBLESS_BLESSING` flag the
        // death path reads. Without this arm the effect fell through
        // to `EFFECT_REGISTRY`, wasn't found, and the buff was
        // dropped whole (the skill cast but nothing landed).
        "NoblesseBless" => vec![skill::effects::SkillEffect::NoblesseBless],
        // Song of Vengeance (305): the combat damage-reflect
        // path isn't modeled, so carry an icon-only marker
        // (like `VampiricAttack`) rather than dropping the buff
        // whole at the empty-effects guard — it must still show
        // and expire.
        "DamageShield" => vec![skill::effects::SkillEffect::DamageShield {
            amount: param("amount").unwrap_or(0.0),
        }],
        // Celestial Shield (1418), Flames of Invincibility (1427),
        // Dance of Medusa (367), Sonic/Force Barrier (442/443): a
        // skill carries two of these, one `BLOCK_HP` and one
        // `BLOCK_MP` (`<effect name="DamageBlock"><type>BLOCK_HP
        // </type></effect>`, a plain string param, not `param()`'s
        // f64). Without this arm the effect fell through to
        // `EFFECT_REGISTRY`, wasn't found, and these short
        // invulnerability shields did nothing.
        "DamageBlock" => {
            let ty = value_at(params, "type", level);
            vec![skill::effects::SkillEffect::DamageBlock {
                block_hp: ty == Some("BLOCK_HP"),
                block_mp: ty == Some("BLOCK_MP"),
            }]
        }
        // `type` picks the Java stat: PHYSICAL (the default) or
        // MAGICAL. Physical Mirror 350 and Magical Mirror 351 carry
        // *only* this effect, so both were dropped whole before it.
        // `type` is a `BasicProperty`: `NONE`, `PHYSICAL` (the
        // default) or **`MAGIC`** — not "MAGICAL", which is the
        // spelling this port first guessed and which would have
        // silently routed every magic reflect into the physical
        // stat. Both Mirrors carry one effect of each kind.
        //
        // Their `<armorTYpe>SHIELD</armorTYpe>` gate is a datapack
        // typo (10 occurrences against 220 correct `<armorType>`).
        // Java matches element names exactly too, so the condition
        // is inert on both sides and is faithfully reproduced by
        // not special-casing it.
        "ReflectSkill" => vec![skill::effects::SkillEffect::ReflectSkill {
            magic: value_at(params, "type", level) == Some("MAGIC"),
            amount: param("amount").unwrap_or(0.0),
        }],
        "PolearmSingleTarget" => {
            vec![skill::effects::SkillEffect::PolearmSingleTarget]
        }
        "Passive" => vec![skill::effects::SkillEffect::Passive],
        // `pump`: `mergeAdd` onto the element stat the effected is strongest
        // in — one gated contribution per element, of which the fold keeps
        // exactly one (see `PumpGate::StrongestAttackAttribute`).
        "AttackAttributeAdd" => crate::model::stats::Element::ALL
            .into_iter()
            .map(|el| {
                skill::effects::SkillEffect::StatModifier(skill::effects::StatModifierEffect {
                    gate: Some(skill::effects::PumpGate::StrongestAttackAttribute(el)),
                    ..match cx.fixed_stat_mod(
                        el.attribute_stat(false),
                        StatModifierType::Diff,
                        param("amount").unwrap_or(0.0),
                        None,
                    ) {
                        skill::effects::SkillEffect::StatModifier(m) => m,
                        _ => unreachable!("fixed_stat_mod builds a StatModifier"),
                    }
                })
            })
            .collect(),
        // `mergeAdd(STAT_BONUS_SKILL_CRITICAL, stat.ordinal())`, Java's
        // ordinal (`STR, INT, DEX, WIT, CON, MEN`), default DEX; the
        // `armorType` condition rides the usual armor mask.
        "StatBonusSkillCritical" => {
            let ordinal = match value_at(params, "stat", level).unwrap_or("DEX") {
                "STR" => 0.0,
                "INT" => 1.0,
                "DEX" => 2.0,
                "WIT" => 3.0,
                "CON" => 4.0,
                "MEN" => 5.0,
                _ => return Some(Vec::new()),
            };
            vec![cx.fixed_stat_mod(
                Stat::StatBonusSkillCritical,
                StatModifierType::Diff,
                ordinal,
                None,
            )]
        }
        // `AbstractStatEffect(params, mulStat, SKILL_POWER_ADD)`: `PER`
        // multiplies the skill-power stat (the registry path), `DIFF` adds to
        // `SKILL_POWER_ADD` instead.
        "PhysicalSkillPower" | "MagicalSkillPower"
            if cx.modifier_mode == StatModifierType::Diff =>
        {
            param("amount")
                .map(|amount| stat_mod(Stat::SkillPowerAdd, amount))
                .into_iter()
                .collect()
        }
        _ => return None,
    })
}
