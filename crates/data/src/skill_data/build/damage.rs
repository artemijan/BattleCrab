use super::super::value_at;
use super::effect::Cx;
use super::semicolon_list;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;
    let param = |key: &str| cx.param(key);
    let list = |key: &str| -> Vec<String> { semicolon_list(params, key, level) };
    let races = || -> Vec<crate::enums::Race> {
        list("races")
            .iter()
            .filter_map(|r| r.parse().ok())
            .collect()
    };

    Some(match xml_name.as_str() {
        // `power` defaults to 0 and the effect is still built; dropping it
        // would make the skill a silent no-op.
        "MagicalDamage" => vec![skill::effects::SkillEffect::MagicalDamage {
            power: param("power").unwrap_or(0.0),
            debuff_modifier: param("debuffModifier").unwrap_or(1.0),
            races: races(),
            race_modifier: param("raceModifier").unwrap_or(1.0),
        }],
        "MagicalDamageRange" => {
            vec![skill::effects::SkillEffect::MagicalDamageRange {
                power: param("power").unwrap_or(0.0),
                shield_def_percent: param("shieldDefPercent").unwrap_or(0.0),
            }]
        }
        // An `amount` param instead of `power` drops the effect.
        "MagicalDamageByAbnormal" if value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::MagicalDamageByAbnormal {
                power: param("power").unwrap_or(0.0),
            }]
        }
        "MagicalDamageByAbnormalSlot" if value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::MagicalDamageByAbnormalSlot {
                power: param("power").unwrap_or(0.0),
                abnormals: list("abnormalType"),
            }]
        }
        "RealDamage" if value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::RealDamage {
                power: param("power").unwrap_or(0.0),
                per: value_at(params, "mode", level) == Some("PER"),
            }]
        }
        "MagicalSoulDamage" => vec![skill::effects::SkillEffect::MagicalSoulDamage {
            power: param("power").unwrap_or(0.0),
        }],
        "MagicalDamageMp" => vec![skill::effects::SkillEffect::MagicalDamageMp {
            power: param("power").unwrap_or(0.0),
            critical: value_at(params, "critical", level) == Some("true"),
            critical_limit: param("criticalLimit").unwrap_or(0.0),
        }],
        "HpDrain" => vec![skill::effects::SkillEffect::HpDrain {
            power: param("power").unwrap_or(0.0),
            percentage: param("percentage").unwrap_or(0.0),
        }],
        "FatalBlow" => vec![skill::effects::SkillEffect::Blow {
            power: param("power").unwrap_or(0.0),
            chance_boost: param("chanceBoost").unwrap_or(0.0),
            critical_chance: Some(param("criticalChance").unwrap_or(0.0)),
            backstab: false,
            abnormals: list("abnormalType"),
            abnormal_power: param("abnormalPower").unwrap_or(1.0),
        }],
        "Backstab" => vec![skill::effects::SkillEffect::Blow {
            power: param("power").unwrap_or(0.0),
            chance_boost: param("chanceBoost").unwrap_or(0.0),
            critical_chance: Some(param("criticalChance").unwrap_or(0.0)),
            backstab: true,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        "SoulBlow" => vec![skill::effects::SkillEffect::Blow {
            power: param("power").unwrap_or(0.0),
            chance_boost: param("chanceBoost").unwrap_or(0.0),
            critical_chance: None,
            backstab: false,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        "Lethal" => vec![skill::effects::SkillEffect::Lethal {
            full_lethal: param("fullLethal").unwrap_or(0.0),
            half_lethal: param("halfLethal").unwrap_or(0.0),
        }],
        // `criticalChance` defaults to 0 here, not 10 as in `PhysicalDamage`.
        "PhysicalDamageHpLink" => {
            vec![skill::effects::SkillEffect::PhysicalDamageHpLink {
                power: param("power").unwrap_or(0.0),
                p_atk_mod: 1.0,
                p_def_mod: 1.0,
                critical_chance: param("criticalChance").unwrap_or(0.0),
                ignore_shield_defence: false,
            }]
        }
        "PhysicalDamage" => vec![skill::effects::SkillEffect::PhysicalDamage {
            power: param("power").unwrap_or(0.0),
            p_atk_mod: param("pAtkMod").unwrap_or(1.0),
            p_def_mod: param("pDefMod").unwrap_or(1.0),
            critical_chance: param("criticalChance").unwrap_or(10.0),
            ignore_shield_defence: value_at(params, "ignoreShieldDefence", level) == Some("true"),
            abnormals: list("abnormalType"),
            abnormal_damage_mod: param("damageModifier").unwrap_or(1.0),
            abnormal_power_mod: param("powerModifier").unwrap_or(1.0),
            races: races(),
            race_modifier: param("raceModifier").unwrap_or(1.0),
        }],
        "MagicalAbnormalDispelDamage" if value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::MagicalAbnormalDispelDamage {
                power: param("power").unwrap_or(0.0),
                abnormal_type: value_at(params, "abnormalType", level)
                    .unwrap_or("NONE")
                    .to_string(),
            }]
        }
        "PhysicalDamageSaveHp" if value_at(params, "amount", level).is_none() => {
            vec![skill::effects::SkillEffect::PhysicalDamageSaveHp {
                power: param("power").unwrap_or(0.0),
                critical_chance: param("criticalChance").unwrap_or(0.0),
                ignore_shield_defence: value_at(params, "ignoreShieldDefence", level)
                    == Some("true"),
                save_hp: param("saveHp").unwrap_or(0.0),
            }]
        }
        "PhysicalDamageWeaponBonus" => {
            #[expect(
                clippy::float_cmp,
                reason = "1 as the XML gives it, compared as in Java"
            )]
            let differs = |bonus: &f64| *bonus != 1.0;
            vec![skill::effects::SkillEffect::PhysicalDamageWeaponBonus {
                power: param("power").unwrap_or(0.0),
                p_def_mod: param("pDefMod").unwrap_or(1.0),
                critical_chance: param("criticalChance").unwrap_or(10.0),
                ignore_shield_defence: value_at(params, "ignoreShieldDefence", level)
                    == Some("true"),
                weapon_bonus: [
                    "SWORD",
                    "BLUNT",
                    "DAGGER",
                    "POLE",
                    "DUALFIST",
                    "BOW",
                    "DUAL",
                    "FIST",
                    "FISHINGROD",
                    "RAPIER",
                    "CROSSBOW",
                    "ANCIENTSWORD",
                    "DUALDAGGER",
                    "TWOHANDCROSSBOW",
                    "DUALBLUNT",
                ]
                .into_iter()
                .filter_map(|name| {
                    param(name)
                        .filter(differs)
                        .map(|bonus| (name.parse().unwrap_or_default(), bonus))
                })
                .collect(),
            }]
        }
        "PhysicalSoulDamage" => vec![skill::effects::SkillEffect::PhysicalSoulDamage {
            power: param("power").unwrap_or(0.0),
            critical_chance: param("criticalChance").unwrap_or(0.0),
            ignore_shield_defence: value_at(params, "ignoreShieldDefence", level) == Some("true"),
        }],
        // A skill that declares `chargeConsume` at skill level spends it at
        // cast time and gets 0 here.
        "EnergyDamage" => vec![skill::effects::SkillEffect::EnergyDamage {
            power: param("power").unwrap_or(0.0),
            critical_chance: param("criticalChance").unwrap_or(10.0),
            p_def_mod: param("pDefMod").unwrap_or(1.0),
            charge_consume: cx.int_param("chargeConsume", 0),
            ignore_shield_defence: value_at(params, "ignoreShieldDefence", level) == Some("true"),
        }],
        "DeathLink" => param("power")
            .map_or_default(|power| vec![skill::effects::SkillEffect::DeathLink { power }]),
        _ => return None,
    })
}
