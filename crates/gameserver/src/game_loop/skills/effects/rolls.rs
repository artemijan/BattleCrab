use super::creature::{creature_level, creature_name};
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::{BaseStats, CombatStats, StatModifiers};
use data::model::formulas;
use data::model::skill::Skill;
use data::model::stats::Stat;
use network::server_packets;

pub(crate) fn skill_power_mul(world: &World, caster_oid: i32, magic: bool) -> f64 {
    let stat = if magic {
        Stat::MagicalSkillPower
    } else {
        Stat::PhysicalSkillPower
    };
    world
        .objects
        .get_component::<StatModifiers>(&caster_oid)
        .map_or(1.0, |m| {
            (1.0 + m.add.get(&stat).copied().unwrap_or(0.0))
                * m.mul.get(&stat).copied().unwrap_or(1.0)
        })
}

pub(crate) fn skill_power_add(world: &World, caster_oid: i32) -> f64 {
    let stat = Stat::SkillPowerAdd;
    crate::game_loop::helpers::stat_value(world, caster_oid, stat, 0.0)
}

pub(super) fn skill_evasion_dodges(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let chance = world
        .objects
        .get_component::<StatModifiers>(&target_oid)
        .and_then(|m| m.skill_evasion.get(&skill.magic_type)?.last().copied())
        .unwrap_or(0.0);
    if chance <= 0.0 || f64::from(world.roll(100)) >= chance {
        return false;
    }
    let (caster_name, target_name) = (
        creature_name(world, caster_oid),
        creature_name(world, target_oid),
    );
    send_sm_to_player(
        world,
        caster_oid,
        server_packets::sm_ids::C1_DODGED_THE_ATTACK,
        &[server_packets::SmParam::Text(target_name)],
    );
    send_sm_to_player(
        world,
        target_oid,
        server_packets::sm_ids::YOU_HAVE_DODGED_C1_S_ATTACK,
        &[server_packets::SmParam::Text(caster_name)],
    );
    true
}

/// `Stat::SkillMastery` holds the `BaseStat` discriminant that drives the
/// chance (-1 for none), not a magnitude.
pub(crate) fn calc_skill_mastery(world: &mut World, caster_oid: i32) -> bool {
    use data::model::stats::{BaseStat, Stat};
    let Some(mods) = world.objects.get_component::<StatModifiers>(&caster_oid) else {
        return false;
    };
    let Some(ordinal) = mods.add.get(&Stat::SkillMastery).copied() else {
        return false;
    };
    let rate = mods
        .mul
        .get(&Stat::SkillMasteryRate)
        .copied()
        .unwrap_or(1.0);
    let Some(base_stat) = BaseStat::from_ordinal(ordinal.to_i32()) else {
        return false;
    };
    let Some(base) = world
        .objects
        .get_component::<BaseStats>(&caster_oid)
        .map(|b| b.get(base_stat))
    else {
        return false;
    };
    let chance = world.data.stat_bonus.bonus(base_stat, base) * rate;
    // The draw is continuous: an integer roll would round fractional chances
    // up.
    (world.roll_f64() * 100.0) < chance
}

pub(in crate::game_loop::skills) fn roll_magic_crit(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let m_crit_rate = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map_or(0.0, |c| c.m_crit_hit);
    let crit_roll = world.roll(1000);
    let (def_m_crit_rate, def_m_crit_add) = crate::game_loop::combat::defence_rates(
        world,
        target_oid,
        Stat::DefenceMagicCriticalRate,
        Stat::DefenceMagicCriticalRateAdd,
    );
    formulas::magic::calc_magic_crit(
        m_crit_rate,
        skill.is_bad(),
        def_m_crit_rate,
        def_m_crit_add,
        creature_level(world, caster_oid),
        creature_level(world, target_oid),
        world.data.combat_caps.max_m_crit_rate,
        crit_roll,
    )
}
