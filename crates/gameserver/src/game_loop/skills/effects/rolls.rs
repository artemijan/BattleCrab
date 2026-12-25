//! Skill rolls and multipliers shared by the effect handlers: the skill-power
//! stats, skill evasion, skill mastery and the magic crit.

use super::creature::{creature_level, creature_name};
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::world::World;
use data::model::components::stats::{BaseStats, CombatStats, StatModifiers};
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets;

/// Java's `damage *= getValue(Stat.PHYSICAL_SKILL_POWER, 1)` /
/// `MAGICAL_SKILL_POWER` — the last multiplier a skill's damage passes
/// through. The physical one is applied by every `PhysicalAttack`-family
/// *effect handler* rather than by the shared formula, and the magical one
/// inside `calcMagicDam`; both land at the same point in the arithmetic, so
/// they share this reader (G34 S4).
pub(crate) fn skill_power_mul(world: &World, caster_oid: i32, magic: bool) -> f64 {
    use data::model::stats::Stat;
    let stat = if magic {
        Stat::MagicalSkillPower
    } else {
        Stat::PhysicalSkillPower
    };
    world
        .objects
        .get_component::<StatModifiers>(&caster_oid)
        .map(|m| {
            (1.0 + m.add.get(&stat).copied().unwrap_or(0.0))
                * m.mul.get(&stat).copied().unwrap_or(1.0)
        })
        .unwrap_or(1.0)
}

/// `getStat().getValue(Stat.SKILL_POWER_ADD, 0)` — flat power the damage
/// formulas add to a skill's own.
pub(crate) fn skill_power_add(world: &World, caster_oid: i32) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&caster_oid)
        .map_or(0.0, |m| {
            data::model::stat_finalize::finalize(m, data::model::stats::Stat::SkillPowerAdd, 0.0)
        })
}

/// `Formulas.calcSkillEvasion` — a flat per-`magicType` dodge chance
/// (`Rnd.get(100) < getSkillEvasionTypeValue(skill.getMagicType())`), granted
/// by `SkillEvasion` (Ultimate Evasion 111, Evasion 446 — both bucket 0, the
/// physical-skill one). Both sides get a message, which is what makes a dodge
/// legible rather than a silent miss.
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
    if chance <= 0.0 || (world.roll(100) as f64) >= chance {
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

/// `Formulas.calcSkillMastery` — the proc that collapses a skill's cooldown to
/// 100 ms (Skill Mastery 330 / 331, Focus Skill Mastery 334).
///
/// `Stat.SKILL_MASTERY` holds the **ordinal of the `BaseStat`** that drives the
/// chance, not a magnitude, and absent (`-1`) means no mastery. The chance is
/// that stat's bonus times `SKILL_MASTERY_RATE`; Java then multiplies by a
/// per-class `Config.SKILL_MASTERY_CHANCE_MULTIPLIERS` table that defaults to
/// `1f` and which this dist does not populate, so it is left out.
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
    // The stored value is *this* enum's discriminant (see `BaseStat::from_name`
    // — Java's ordinal ordering differs and must not be copied across).
    let Some(base_stat) = BaseStat::from_ordinal(ordinal as i32) else {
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
    // Java draws a **continuous** value, not a 0-99 integer:
    //
    // ```java
    // return ((Rnd.nextDouble() * 100.) < (chance * Config.SKILL_MASTERY_CHANCE_MULTIPLIERS[…]));
    // ```
    //
    // `roll(100) < chance` rounds every fractional chance *up* — a 30.2 %
    // mastery lands on 31 of 100 integers. The base-stat bonus table is full of
    // fractions (it is a per-point curve, not a per-point step), so almost every
    // real chance here has one.
    (world.roll_f64() * 100.0) < chance
}

/// `Formulas.calcCrit` for a magic skill: one roll.
pub(in crate::game_loop::skills) fn roll_magic_crit(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let m_crit_rate = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map(|c| c.m_crit_hit)
        .unwrap_or(0.0);
    let crit_roll = world.roll(1000);
    // `DEFENCE_MAGIC_CRITICAL_RATE`/`_ADD` are the **target's**, read only when
    // the skill has a negative effect.
    let (def_m_crit_rate, def_m_crit_add) =
        crate::game_loop::combat::defence_magic_crit_rate(world, target_oid);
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
