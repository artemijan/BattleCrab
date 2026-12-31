use super::CastCtx;
use crate::game_loop::helpers;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::Buffs;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets::{SmParam, sm_ids};

/// Magic damage with all its multipliers, `MAGICAL_SKILL_POWER` included.
/// `m_def` is passed in so that a shield block can be folded in first;
/// `is_drain` only picks the failure message.
pub(super) fn magic_damage(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    m_def: f64,
    is_drain: bool,
    mcrit: bool,
) -> f64 {
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid);
    magic_damage_with(world, ctx, skill, m_atk, power, m_def, is_drain, mcrit)
}

/// Spiritshots change nothing for a tick and it never crits, but the failure
/// roll is made on every tick.
pub(crate) fn magical_dot_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
) -> f64 {
    let ctx = CastCtx {
        caster_oid,
        target_oid,
        can_crit: false,
        ss: false,
        sps: false,
        bss: false,
        shots_bonus: 1.0,
        heal_caster: formulas::heal::HealCaster::Npc,
    };
    let m_def = effects::target_m_def(world, target_oid);
    magic_damage(world, &ctx, skill, power, m_def, false, false)
}

#[allow(clippy::too_many_arguments)]
fn magic_damage_with(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    m_atk: f64,
    power: f64,
    m_def: f64,
    is_drain: bool,
    mcrit: bool,
) -> f64 {
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        shots_bonus,
        ..
    } = *ctx;
    let failure = effects::roll_magic_failure(world, caster_oid, target_oid, skill, is_drain);
    let damage = formulas::magic::calc_magic_dam(
        m_atk,
        m_def,
        power + effects::rolls::skill_power_add(world, caster_oid),
        mcrit,
        crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, true),
        formulas::magic::spiritshot_bonus(sps, bss, shots_bonus),
        failure,
        effects::random_damage_multiplier_of(world, caster_oid),
    ) * effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::skill_trait_mod(world, caster_oid, target_oid, skill, false)
        * effects::rolls::skill_power_mul(world, caster_oid, true)
        * effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
    let crit_add = if mcrit {
        crate::game_loop::combat::crit_damage_add_skill(world, caster_oid, target_oid, true)
    } else {
        0.0
    };
    formulas::magic::finish_magic_dam(damage, crit_add)
}

pub(super) fn apply_magic_hit(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    damage: f64,
    mcrit: bool,
) {
    effects::apply_skill_damage(
        world,
        ctx.caster_oid,
        ctx.target_oid,
        effects::SkillHit {
            damage,
            crit: mcrit,
            is_magic: true,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(crate) fn has_debuff(world: &World, oid: i32) -> bool {
    world.objects.get_component::<Buffs>(&oid).is_some_and(|b| {
        b.0.iter().any(|e| {
            !e.passive
                && world
                    .data
                    .skill_data
                    .get(e.skill_id, e.skill_level)
                    .is_some_and(data::model::skill::Skill::is_debuff_type)
        })
    })
}

pub(in crate::game_loop::skills) fn magical_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    debuff_modifier: f64,
    races: &[data::enums::Race],
    race_modifier: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    if has_debuff(world, ctx.target_oid) {
        damage *= debuff_modifier;
    }
    if crate::game_loop::skills::conditions::state::race_of(world, ctx.target_oid)
        .is_some_and(|r| races.contains(&r))
    {
        damage *= race_modifier;
    }
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(in crate::game_loop::skills) fn magical_attack_by_abnormal_slot(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(in crate::game_loop::skills) fn magical_abnormal_dispel_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    abnormal_type: &str,
) {
    if crate::game_loop::helpers::is_alike_dead(world, ctx.caster_oid) || abnormal_type == "NONE" {
        return;
    }
    let stripped = effects::expire_buffs_where(world, ctx.target_oid, |_, b| {
        !b.passive && b.abnormal_type == abnormal_type
    });
    if stripped == 0 {
        return;
    }
    magical_attack_by_abnormal_slot(world, ctx, skill, power);
}

/// The damage is scaled by `(count * 0.3 + 1.3) / 4`, counting the target's
/// `BUFF`-type buffs only, less every hidden buff of any type.
pub(in crate::game_loop::skills) fn magical_attack_by_abnormal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use data::model::skill::target::OperateType;
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    let buff_count = world
        .objects
        .get_component::<Buffs>(&ctx.target_oid)
        .map_or(0, |b| {
            b.0.iter()
                .filter(|e| !e.passive)
                .filter(|e| {
                    world
                        .data
                        .skill_data
                        .get(e.skill_id, e.skill_level)
                        .is_some_and(|s| {
                            !s.is_triggered_skill
                                && !s.is_dance()
                                && s.operate_type != OperateType::Toggle
                                && !s.is_debuff
                        })
                })
                .count()
                .to_i64()
                - b.0
                    .iter()
                    .filter(|e| !e.passive && !e.in_use)
                    .count()
                    .to_i64()
        });
    damage *= ((buff_count.to_f64() * 0.3) + 1.3) / 4.0;
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// `None`, so the effect lands nothing, for a non-player caster or a refused
/// charge spend.
pub(in crate::game_loop::skills) fn spend_soul_charges(
    world: &mut World,
    caster_oid: i32,
    skill: &Skill,
) -> Option<i32> {
    let charges = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)?
        .charges;
    let souls = skill.soul_max_consume_count.min(charges);
    if !effects::charges::decrease_charges(world, caster_oid, souls) {
        helpers::send_sm_to_player(
            world,
            caster_oid,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[skill.name_param()],
        );
        return None;
    }
    Some(souls)
}

pub(in crate::game_loop::skills) fn magical_soul_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let Some(souls) = spend_soul_charges(world, ctx.caster_oid, skill) else {
        return;
    };
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid) * (1.0 + f64::from(souls) * 0.022);
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage_with(world, ctx, skill, m_atk, power, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// A perfect shield block caps the hit at 1.
pub(in crate::game_loop::skills) fn magical_attack_range(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    shield_def_percent: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let (target_shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    let shield = crate::game_loop::combat::roll_shield_use(world, caster_oid, target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
        let mut m_def = effects::target_m_def(world, target_oid);
        if shield == formulas::physical::SHIELD_SUCCEED {
            m_def += (target_shield_def * shield_def_percent) / 100.0;
        }
        magic_damage(world, ctx, skill, power, m_def, false, mcrit)
    };
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(in crate::game_loop::skills) fn magical_attack_mp(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    critical: bool,
    critical_limit: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        shots_bonus,
        ..
    } = *ctx;
    if crate::game_loop::skills::abnormal::is_mp_blocked(world, target_oid)
        || crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid)
    {
        return;
    }
    let m_atk = effects::caster_m_atk(world, caster_oid);
    let m_def = effects::target_m_def(world, target_oid);
    let shielded = skill.is_debuff
        && (effects::control::consume_abnormal_shield(world, target_oid)
            || crate::game_loop::skills::abnormal::is_debuff_blocked(world, target_oid));
    let defence = if skill.is_bad() { m_def } else { 0.0 };
    if shielded || !formulas::magic::calc_magic_affected(m_atk, defence, world.roll_gaussian()) {
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::YOUR_ATTACK_HAS_FAILED);
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::C1_RESISTED_C2_S_DRAIN,
            &[
                SmParam::Text(effects::caster_display_name(world, target_oid)),
                SmParam::Text(effects::caster_display_name(world, caster_oid)),
            ],
        );
        return;
    }

    if helpers::is_alike_dead(world, caster_oid) {
        return;
    }
    let (shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    let shield = crate::game_loop::combat::roll_shield_use(world, caster_oid, target_oid);

    // A magic skill's crit roll ignores `magicCriticalRate` and reads the
    // caster's magic crit stat.
    let drain_crit = critical && ctx.roll_mcrit(world, skill);
    let target_max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| f64::from(v.max_mp));
    let sapphire_bonus = crate::game_loop::combat::attack::players_inventory(world, caster_oid)
        .and_then(data::model::brooch_jewel::active_sapphire)
        .map_or(0.0, |j| j.bonus);
    // A perfect block returns 1 before the failure roll and the crit line.
    let perfect = shield == formulas::physical::SHIELD_PERFECT;
    let damage = if perfect {
        1.0
    } else {
        let failure = effects::support::roll_mana_failure(world, caster_oid, target_oid, skill);
        formulas::magic::calc_mana_dam(
            m_atk,
            m_def
                + if shield == formulas::physical::SHIELD_SUCCEED {
                    shield_def
                } else {
                    0.0
                },
            target_max_mp,
            power,
            formulas::magic::mana_spiritshot_bonus(sps, bss, shots_bonus, sapphire_bonus),
            failure,
            drain_crit,
            critical_limit,
            // Mana drain is the one damage formula that does not ignore the
            // target's trait resistance.
            effects::calc_general_trait_bonus(
                world,
                caster_oid,
                target_oid,
                skill.trait_type,
                false,
            ),
            effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill)),
        )
    };

    let drained = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let drained = v.cur_mp.min(damage.max(0.0));
        if damage > 0.0 {
            v.cur_mp -= drained;
        }
        drained
    };
    if damage > 0.0 {
        effects::stop_effects_on_damage(world, target_oid);
    }
    if drain_crit && !perfect {
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::M_CRITICAL);
    }
    helpers::send_sm_to_player(
        world,
        target_oid,
        sm_ids::S2_S_MP_HAS_BEEN_DRAINED_BY_C1,
        &[
            SmParam::Text(effects::caster_display_name(world, caster_oid)),
            SmParam::Int(drained.to_i32()),
        ],
    );
    helpers::send_sm_to_player(
        world,
        caster_oid,
        sm_ids::YOUR_OPPONENT_S_MP_WAS_REDUCED_BY_S1,
        &[SmParam::Int(drained.to_i32())],
    );
    effects::broadcast_vitals(world, target_oid);
}

pub(in crate::game_loop::skills) fn death_link(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(v) = world.objects.get_component::<Vitals>(&caster_oid).copied() else {
        return;
    };
    if v.dead {
        return;
    }
    let scaled = power * (-((v.cur_hp * 2.0) / f64::from(v.max_hp)) + 2.0);
    let m_def = effects::target_m_def(world, target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, scaled, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}
