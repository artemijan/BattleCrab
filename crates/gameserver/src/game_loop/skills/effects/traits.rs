use super::creature_level;
use crate::game_loop::npc::npc_name_or_empty;
use crate::game_loop::npc::npc_template;
use crate::game_loop::skills::abnormal::find_buff;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::Buffs;
use data::model::components::stats::{AttackTraits, BaseStats};
use data::model::formulas;
use data::model::skill::BuffSlot;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

pub(crate) fn caster_display_name(world: &World, oid: i32) -> String {
    if let Some(p) = world.objects.get_component::<data::model::Player>(&oid) {
        return p.shown_name().to_string();
    }
    npc_name_or_empty(world, oid)
}

/// Unlike [`creature_level`], does not resolve a cubic to its owner.
pub(crate) fn player_or_npc_level(world: &World, oid: i32) -> i32 {
    if let Some(p) = world.objects.get_component::<data::model::Player>(&oid) {
        return p.level;
    }
    npc_template(world, oid).map_or(1, |t| t.level)
}

pub(crate) fn level_mod_of(world: &World, oid: i32) -> f64 {
    if let Some(p) = world.objects.get_component::<data::model::Player>(&oid) {
        return world
            .data
            .transforms
            .level_mod(p.transform_id, p.is_female, p.level);
    }
    data::model::formulas::physical::level_mod(player_or_npc_level(world, oid))
}

/// STR unless `StatBonusSkillCritical` names another stat; an ordinal outside
/// the range is STR too, which two DEX effects summing together can produce.
pub(crate) fn skill_crit_stat_bonus(world: &World, oid: i32) -> f64 {
    use data::model::stats::BaseStat;
    let stat = BaseStat::from_java_ordinal(i32::from(
        crate::game_loop::helpers::stat_value(
            world,
            oid,
            data::model::stats::Stat::StatBonusSkillCritical,
            0.0,
        )
        .to_i8(),
    ))
    .unwrap_or(BaseStat::Str);
    let value = match world.objects.get_component::<BaseStats>(&oid) {
        Some(b) => Some(b.get(stat)),
        None => npc_template(world, oid).map(|t| match stat {
            BaseStat::Str => t.base_str,
            BaseStat::Int => t.base_int,
            BaseStat::Dex => t.base_dex,
            BaseStat::Wit => t.base_wit,
            BaseStat::Con => t.base_con,
            BaseStat::Men => t.base_men,
            BaseStat::Cha | BaseStat::Luc => 0,
        }),
    };
    value.map_or(1.0, |v| world.data.stat_bonus.bonus(stat, v))
}

pub(crate) fn roll_physical_skill_crit(
    world: &mut World,
    caster_oid: i32,
    critical_chance: f64,
) -> bool {
    let skill_crit_rate = world
        .objects
        .get_component::<data::model::components::stats::CombatStats>(&caster_oid)
        .map_or(0.0, |c| c.p_skill_crit_rate);
    let str_bonus = skill_crit_stat_bonus(world, caster_oid);
    let max_rate = world.data.combat_caps.max_p_skill_crit_rate;
    data::model::formulas::physical::calc_physical_skill_crit(
        critical_chance,
        skill_crit_rate,
        str_bonus,
        max_rate,
        world.roll(1000),
    )
}

/// `ignore_resistance`: damage formulas pass true (a resistance does not soften
/// the damage), the landing roll false. Invulnerability applies to every trait
/// group, and a target with no `DefenceTraits` still gets the attacker's own
/// bonus.
pub(crate) fn calc_general_trait_bonus(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    trait_type: data::model::skill::traits::TraitType,
    ignore_resistance: bool,
) -> f64 {
    use data::model::components::stats::DefenceTraits;
    use data::model::skill::traits::TraitType;
    if trait_type == TraitType::None {
        return 1.0;
    }
    let traits = world.objects.get_component::<DefenceTraits>(&target_oid);
    if traits.is_some_and(|t| t.invulnerable.contains(&trait_type)) {
        return 0.0;
    }
    match trait_type.group() {
        2 => {
            if !has_attack_trait(world, attacker_oid, trait_type)
                || !traits.is_some_and(|t| t.resist.contains_key(&trait_type))
            {
                return 1.0;
            }
        }
        3 => {
            if ignore_resistance {
                return 1.0;
            }
        }
        _ => return 1.0,
    }
    let defence = traits
        .and_then(|t| t.resist.get(&trait_type).copied())
        .unwrap_or(0.0);
    // A negative defence trait is a vulnerability, so the result can exceed
    // 1.0; it is only floored.
    (attack_trait(world, attacker_oid, trait_type) - defence).max(0.05)
}

fn attack_trait(world: &World, oid: i32, trait_type: data::model::skill::traits::TraitType) -> f64 {
    world.comp_or(oid, 1.0, |t: &AttackTraits| t.of(trait_type))
}

/// Membership, not value: an unbuffed attacker's value is 1.0, yet it does not
/// have the trait.
fn has_attack_trait(
    world: &World,
    oid: i32,
    trait_type: data::model::skill::traits::TraitType,
) -> bool {
    world
        .objects
        .get_component::<data::model::components::stats::AttackTraits>(&oid)
        .is_some_and(|at| at.values.contains_key(&trait_type))
}

pub(crate) fn calc_weapon_trait_bonus(world: &World, attacker_oid: i32, target_oid: i32) -> f64 {
    let weapon_trait = data::model::skill::traits::TraitType::of_weapon(
        crate::game_loop::combat::ranged::attack_type(world, attacker_oid),
    );
    let defence = world
        .objects
        .get_component::<data::model::components::stats::DefenceTraits>(&target_oid)
        .and_then(|d| d.resist.get(&weapon_trait).copied())
        .unwrap_or(0.0);
    (1.0 - defence).max(0.22)
}

/// The invulnerability test here is on the skill's own trait, not the loop
/// variable.
pub(crate) fn calc_weakness_bonus(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    skill_trait: data::model::skill::traits::TraitType,
) -> f64 {
    use data::model::components::stats::DefenceTraits;
    let Some(defence) = world.objects.get_component::<DefenceTraits>(&target_oid) else {
        return 1.0;
    };
    if defence.invulnerable.contains(&skill_trait) {
        return 1.0;
    }
    let mut result = 1.0;
    for weakness in data::model::skill::traits::TraitType::ALL_WEAKNESS {
        if weakness == skill_trait {
            continue;
        }
        let Some(def) = defence.resist.get(&weakness).copied() else {
            continue;
        };
        if !has_attack_trait(world, attacker_oid, weakness) {
            continue;
        }
        result *= (attack_trait(world, attacker_oid, weakness) - def).max(0.05);
    }
    result
}

/// `skill` `None` is an auto-attack. 1.0 for a pair that is neither playable
/// against playable nor involves an `Attackable`.
pub(crate) fn pvp_pve_bonus(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    skill: Option<&Skill>,
) -> f64 {
    use data::model::stats::Stat;

    let mul = |oid: i32, stat: Stat| crate::game_loop::helpers::stat_value(world, oid, stat, 1.0);

    let is_playable = |oid: i32| crate::game_loop::helpers::is_playable(world, oid);
    let template = |oid: i32| {
        world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .and_then(|n| world.data.npc_data.get(n.npc_id))
    };
    let is_attackable =
        |oid: i32| template(oid).is_some_and(data::npc_data::NpcTemplate::is_attackable_class);

    if is_playable(attacker_oid) && is_playable(target_oid) {
        let (atk_stat, def_stat) = match skill {
            None => (
                Stat::PvpPhysicalAttackDamage,
                Stat::PvpPhysicalAttackDefence,
            ),
            Some(s) if s.magic_type == 1 => {
                (Stat::PvpMagicalSkillDamage, Stat::PvpMagicalSkillDefence)
            }
            Some(_) => (Stat::PvpPhysicalSkillDamage, Stat::PvpPhysicalSkillDefence),
        };
        let rhand = crate::game_loop::combat::attack::active_weapon_id(world, attacker_oid);
        let dragon_defense = if world
            .data
            .item_data
            .get(rhand)
            .is_some_and(|t| t.is_dragon_weapon)
        {
            mul(target_oid, Stat::DragonWeaponDefence)
        } else {
            1.0
        };
        return (dragon_defense
            * formulas::progression::calculate_pvp_pve_bonus(
                mul(attacker_oid, atk_stat),
                mul(target_oid, def_stat),
                1.0,
                1.0,
                1.0,
            ))
        .max(0.05);
    }

    if is_attackable(target_oid) || is_attackable(attacker_oid) {
        let (atk_stat, def_stat, raid_def_stat) = match skill {
            None => (
                Stat::PvePhysicalAttackDamage,
                Stat::PvePhysicalAttackDefence,
                Stat::PveRaidPhysicalAttackDefence,
            ),
            Some(s) if s.magic_type == 1 => (
                Stat::PveMagicalSkillDamage,
                Stat::PveMagicalSkillDefence,
                Stat::PveRaidMagicalSkillDefence,
            ),
            Some(_) => (
                Stat::PvePhysicalSkillDamage,
                Stat::PvePhysicalSkillDefence,
                Stat::PveRaidPhysicalSkillDefence,
            ),
        };
        // The raid stats are read off the attacker for both the damage and the
        // defence half.
        let attacker_is_raid =
            template(attacker_oid).is_some_and(data::npc_data::NpcTemplate::is_raid);
        let raid_defence = if attacker_is_raid {
            mul(attacker_oid, raid_def_stat)
        } else {
            1.0
        };
        let penalty = formulas::progression::npc_level_damage_penalty(
            &world.cfg.npc.skill_dmg_penalty_for_lvl_differences,
            creature_level(world, target_oid),
            creature_level(world, attacker_oid),
            template(target_oid).is_some_and(data::npc_data::NpcTemplate::is_raid),
            world.cfg.npc.min_npc_level_for_dmg_penalty,
        );
        return formulas::progression::calculate_pvp_pve_bonus(
            mul(attacker_oid, atk_stat),
            mul(target_oid, def_stat),
            1.0,
            raid_defence,
            penalty,
        )
        .max(0.05);
    }

    1.0
}

pub(crate) fn calc_attack_trait_bonus(world: &World, attacker_oid: i32, target_oid: i32) -> f64 {
    let weapon = calc_weapon_trait_bonus(world, attacker_oid, target_oid);
    if weapon == 0.0 {
        return 0.0;
    }
    let mut weakness = 1.0;
    for t in data::model::skill::traits::TraitType::ALL_WEAKNESS {
        weakness *= calc_general_trait_bonus(world, attacker_oid, target_oid, t, true);
        if weakness == 0.0 {
            return 0.0;
        }
    }
    (weapon * weakness).max(0.05)
}

pub(crate) fn merge_defence_traits(
    world: &mut World,
    target_oid: i32,
    traits: &[(data::model::skill::traits::TraitType, f64)],
) {
    use data::model::components::stats::DefenceTraits;
    if traits.is_empty() {
        return;
    }
    if world
        .objects
        .get_component::<DefenceTraits>(&target_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&target_oid, DefenceTraits::default());
    }
    if let Some(dt) = world
        .objects
        .get_component_mut::<DefenceTraits>(&target_oid)
    {
        for &(t, value) in traits {
            // A value of 1.0 or more means outright invulnerability, not 100 %
            // resistance.
            if value < 1.0 {
                *dt.resist.entry(t).or_insert(0.0) += value;
            } else {
                dt.invulnerable.insert(t);
            }
        }
    }
}

/// The table's identity is 1.0, so an amount of 30 reads as 1.30.
pub(crate) fn merge_attack_traits(
    world: &mut World,
    target_oid: i32,
    traits: &[(data::model::skill::traits::TraitType, f64)],
) {
    use data::model::components::stats::AttackTraits;
    if traits.is_empty() {
        return;
    }
    if world
        .objects
        .get_component::<AttackTraits>(&target_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&target_oid, AttackTraits::default());
    }
    if let Some(at) = world.objects.get_component_mut::<AttackTraits>(&target_oid) {
        for &(t, value) in traits {
            *at.values.entry(t).or_insert(1.0) += value;
        }
    }
}

pub(crate) fn remove_attack_traits(
    world: &mut World,
    target_oid: i32,
    traits: &[(data::model::skill::traits::TraitType, f64)],
) {
    use data::model::components::stats::AttackTraits;
    let Some(at) = world.objects.get_component_mut::<AttackTraits>(&target_oid) else {
        return;
    };
    for &(t, value) in traits {
        if let Some(cur) = at.values.get_mut(&t) {
            *cur -= value;
            if (*cur - 1.0).abs() < 1e-9 {
                at.values.remove(&t);
            }
        }
    }
}

pub(crate) fn remove_defence_traits(
    world: &mut World,
    target_oid: i32,
    traits: &[(data::model::skill::traits::TraitType, f64)],
) {
    use data::model::components::stats::DefenceTraits;
    let Some(dt) = world
        .objects
        .get_component_mut::<DefenceTraits>(&target_oid)
    else {
        return;
    };
    for &(t, value) in traits {
        if value < 1.0 {
            if let Some(cur) = dt.resist.get_mut(&t) {
                *cur -= value;
                // Drop the trait only at exactly 0: a negative remainder is a
                // vulnerability and stays.
                if cur.abs() < 1e-9 {
                    dt.resist.remove(&t);
                }
            }
        } else {
            dt.invulnerable.remove(&t);
        }
    }
}

pub(crate) fn merge_skill_rates(world: &mut World, target_oid: i32, skill: &Skill) {
    use data::model::components::stats::SkillRateStats;
    let rates = skill_rate_factors(skill);
    if rates.is_empty() {
        return;
    }
    if world
        .objects
        .get_component::<SkillRateStats>(&target_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&target_oid, SkillRateStats::default());
    }
    if let Some(rs) = world
        .objects
        .get_component_mut::<SkillRateStats>(&target_oid)
    {
        for (kind, magic_type, factor) in rates {
            let table = match kind {
                RateKind::MpConsume => &mut rs.mp_consume,
                RateKind::Reuse => &mut rs.reuse,
            };
            *table.entry(magic_type).or_insert(1.0) *= factor;
        }
    }
}

/// Passive rates are rebuilt wholesale, never merged and unmerged like buff
/// rates, so this is idempotent.
pub(crate) fn refresh_passive_skill_rates(world: &mut World, object_id: i32) {
    use data::model::components::skills::SkillBook;
    use data::model::components::stats::SkillRateStats;
    use data::model::skill::target::OperateType;

    let Some(book) = world.objects.get_component::<SkillBook>(&object_id) else {
        return;
    };
    if !world
        .objects
        .has_component::<data::model::inventory::Inventory>(&object_id)
    {
        return;
    }
    let target = crate::game_loop::skills::conditions::passive_target(world, object_id);
    let mut mp: rustc_hash::FxHashMap<i32, f64> = rustc_hash::FxHashMap::default();
    let mut reuse: rustc_hash::FxHashMap<i32, f64> = rustc_hash::FxHashMap::default();
    for (&skill_id, &level) in &book.0 {
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        if skill.operate_type != OperateType::Passive {
            continue;
        }
        if !crate::game_loop::skills::conditions::passive_stat_gate(world, object_id, target, skill)
        {
            continue;
        }
        for (kind, magic_type, factor) in skill_rate_factors(skill) {
            let table = match kind {
                RateKind::MpConsume => &mut mp,
                RateKind::Reuse => &mut reuse,
            };
            *table.entry(magic_type).or_insert(1.0) *= factor;
        }
    }
    if mp.is_empty()
        && reuse.is_empty()
        && world
            .objects
            .get_component::<SkillRateStats>(&object_id)
            .is_none()
    {
        return;
    }
    if world
        .objects
        .get_component::<SkillRateStats>(&object_id)
        .is_none()
    {
        world
            .objects
            .add_components(&object_id, SkillRateStats::default());
    }
    if let Some(rs) = world
        .objects
        .get_component_mut::<SkillRateStats>(&object_id)
    {
        rs.passive_mp_consume = mp;
        rs.passive_reuse = reuse;
    }
}

pub(crate) fn remove_skill_rates(world: &mut World, target_oid: i32, skill: &Skill) {
    use data::model::components::stats::SkillRateStats;
    let rates = skill_rate_factors(skill);
    if rates.is_empty() {
        return;
    }
    let Some(rs) = world
        .objects
        .get_component_mut::<SkillRateStats>(&target_oid)
    else {
        return;
    };
    for (kind, magic_type, factor) in rates {
        let table = match kind {
            RateKind::MpConsume => &mut rs.mp_consume,
            RateKind::Reuse => &mut rs.reuse,
        };
        // A -100 rate merged a factor of 0, which no division undoes: the
        // bucket is reset to 1, dropping any other live factor in it.
        if factor == 0.0 {
            table.remove(&magic_type);
            continue;
        }
        if let Some(cur) = table.get_mut(&magic_type) {
            *cur /= factor;
            if (*cur - 1.0).abs() < 1e-9 {
                table.remove(&magic_type);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RateKind {
    MpConsume,
    Reuse,
}

fn skill_rate_factors(skill: &Skill) -> Vec<(RateKind, i32, f64)> {
    skill
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::MagicMpCost { magic_type, amount } => {
                Some((RateKind::MpConsume, *magic_type, amount / 100.0 + 1.0))
            }
            SkillEffect::Reuse { magic_type, amount } => {
                Some((RateKind::Reuse, *magic_type, amount / 100.0 + 1.0))
            }
            _ => None,
        })
        .filter(|(_, _, factor)| (factor - 1.0).abs() > 1e-9)
        .collect()
}

pub(crate) fn mp_consume_for(world: &World, caster_oid: i32, skill: &Skill) -> i32 {
    let mut mp_consume = f64::from(skill.mp_consume);
    if skill.is_dance() && world.cfg.character.dance_consume_additional_mp {
        let dances = world
            .objects
            .get_component::<Buffs>(&caster_oid)
            .map_or(0, |b| {
                b.0.iter().filter(|x| x.slot == BuffSlot::Dance).count()
            });
        if dances > 0 {
            mp_consume += dances.to_f64() * (f64::from(skill.mp_consume) / 2.0).ceil();
        }
    }
    (mp_consume * skill_rate(world, caster_oid, skill, RateKind::MpConsume)).to_i32()
}

pub(crate) fn reuse_time_for(world: &World, caster_oid: i32, skill: &Skill) -> i32 {
    if skill.static_reuse || skill.is_static() {
        return skill.reuse_delay;
    }
    (f64::from(skill.reuse_delay) * skill_rate(world, caster_oid, skill, RateKind::Reuse)).to_i32()
}

fn skill_rate(world: &World, caster_oid: i32, skill: &Skill, kind: RateKind) -> f64 {
    world
        .objects
        .get_component::<data::model::components::stats::SkillRateStats>(&caster_oid)
        .map_or(1.0, |rs| {
            let (buffs, passives) = match kind {
                RateKind::MpConsume => (&rs.mp_consume, &rs.passive_mp_consume),
                RateKind::Reuse => (&rs.reuse, &rs.passive_reuse),
            };
            buffs.get(&skill.magic_type).copied().unwrap_or(1.0)
                * passives.get(&skill.magic_type).copied().unwrap_or(1.0)
        })
}

pub(crate) fn maybe_buff_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    find_buff(world, object_id, |b| b.skill_id == skill_id).map(|b| b.skill_level)
}
