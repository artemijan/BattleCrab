use super::{holds_effect, started_skills};
use crate::game_loop::combat::DamageHit;
use crate::game_loop::world::World;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

/// Never cleared when the buff ends: the listener goes with the buff, and the
/// next start rewrites the values.
pub(in crate::game_loop::skills::effects) fn absorb_damage_start(
    world: &mut World,
    effected: i32,
    damage: f64,
    per: bool,
) {
    use data::model::components::skills::AbsorbDamagePools;
    let amount = damage;
    if !world.objects.has_component::<AbsorbDamagePools>(&effected) {
        world
            .objects
            .add_components(&effected, AbsorbDamagePools::default());
    }
    if let Some(pools) = world
        .objects
        .get_component_mut::<AbsorbDamagePools>(&effected)
    {
        if per {
            pools.per = amount;
        } else {
            pools.diff = amount;
        }
    }
}

/// Listeners run in the order the buffs started, each seeing the event's own
/// damage; the last override wins. `None` when nothing overrode.
pub(crate) fn absorb_damage(
    world: &mut World,
    victim: i32,
    attacker: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    use data::model::components::skills::AbsorbDamagePools;
    enum Listener {
        Absorb(i32, bool),
        Barrier(f64),
    }
    let listeners: Vec<Listener> = started_skills(world, victim)
        .into_iter()
        .flat_map(|s| {
            let id = s.id;
            s.effects.into_iter().filter_map(move |e| match e {
                SkillEffect::AbsorbDamage { per, .. } => Some(Listener::Absorb(id, per)),
                SkillEffect::SphericBarrier { amount } => Some(Listener::Barrier(amount)),
                _ => None,
            })
        })
        .collect();
    let mut out = None;
    for listener in listeners {
        let (skill_id, per) = match listener {
            Listener::Barrier(range) => {
                if crate::game_loop::space::distance::distance_3d(world, attacker, victim)
                    .is_some_and(|d| d > range)
                {
                    out = Some(0.0);
                }
                continue;
            }
            Listener::Absorb(..) if hit.dot => continue,
            Listener::Absorb(skill_id, per) => (skill_id, per),
        };
        let pools = world
            .objects
            .get_component::<AbsorbDamagePools>(&victim)
            .copied()
            .unwrap_or_default();
        if per {
            out = Some(damage - (damage / 100.0) * pools.per);
            continue;
        }
        let new_left = (pools.diff - damage).max(0.0);
        out = Some((damage - pools.diff).max(0.0));
        if new_left > 0.0 {
            if let Some(p) = world
                .objects
                .get_component_mut::<AbsorbDamagePools>(&victim)
            {
                p.diff = new_left;
            }
        } else if crate::game_loop::skills::abnormal::has_buff(world, victim, skill_id) {
            crate::game_loop::skills::effects::handle_buff_expire(world, victim, skill_id);
        }
    }
    out
}

pub(crate) fn can_cheat_death(world: &World, player: i32) -> bool {
    started_skills(world, player)
        .iter()
        .any(|s| s.has_effect(|e| matches!(e, SkillEffect::CheatDeath { .. })))
        && !crate::game_loop::skills::effects::damage::has_any_abnormal(
            world,
            player,
            &[
                "BLOCK_RESURRECTION".to_string(),
                "RESIST_CHEAT_DEATH".to_string(),
            ],
        )
}

pub(crate) fn cheat_death(world: &mut World, player: i32) {
    use data::model::components::stats::Vitals;
    let listeners: Vec<(Skill, SkillEffect)> = started_skills(world, player)
        .into_iter()
        .flat_map(|s| {
            s.effects
                .clone()
                .into_iter()
                .filter(|e| matches!(e, SkillEffect::CheatDeath { .. }))
                .map(move |e| (s.clone(), e))
        })
        .collect();
    for (skill, effect) in listeners {
        let SkillEffect::CheatDeath {
            hp,
            mp,
            cp,
            hp_percent,
            mp_percent,
            cp_percent,
            removed,
            trigger_skills,
        } = effect
        else {
            continue;
        };
        let set = |world: &mut World, hp: Option<f64>, mp: Option<f64>, cp: Option<f64>| {
            if let Some(v) = world.objects.get_component_mut::<Vitals>(&player) {
                if let Some(hp) = hp {
                    v.cur_hp = hp.min(f64::from(v.max_hp));
                }
                if let Some(mp) = mp {
                    v.cur_mp = mp.min(f64::from(v.max_mp));
                }
            }
            if let Some(cp) = cp
                && let Some(p) = world
                    .objects
                    .get_component_mut::<data::model::components::stats::PlayerVitals>(&player)
            {
                p.cur_cp = cp.min(f64::from(p.max_cp));
            }
        };
        let fixed = |v: i32, floor: i32| (v > floor).then_some(f64::from(v));
        set(world, fixed(hp, 0), fixed(mp, -1), fixed(cp, -1));
        let (max_hp, max_mana) = world
            .objects
            .get_component::<Vitals>(&player)
            .map_or((0.0, 0.0), |v| (f64::from(v.max_hp), f64::from(v.max_mp)));
        let max_combat = world
            .objects
            .get_component::<data::model::components::stats::PlayerVitals>(&player)
            .map_or(0.0, |p| f64::from(p.max_cp));
        let max_hp = crate::game_loop::helpers::stat_value(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableHp,
            max_hp,
        );
        let max_combat = crate::game_loop::helpers::stat_value(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableCp,
            max_combat,
        );
        let max_mana = crate::game_loop::helpers::stat_value(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableMp,
            max_mana,
        );
        let share =
            |max: f64, pct: i32, floor: i32| (pct > floor).then(|| max * f64::from(pct) / 100.0);
        set(
            world,
            share(max_hp, hp_percent, 0),
            share(max_mana, mp_percent, -1),
            share(max_combat, cp_percent, -1),
        );
        for (id, level) in trigger_skills {
            if let Some(called) = world.data.skill_data.get(id, level).cloned() {
                crate::game_loop::skills::cast::trigger_cast(world, player, player, called);
            }
        }
        if removed && skill.operate_type != data::model::skill::target::OperateType::Passive {
            crate::game_loop::skills::effects::handle_buff_expire(world, player, skill.id);
        }
    }
    // The damage path that called this broadcasts the pools once it returns.
}

/// The first holder of a skill id keeps its level; a level below 1 matches any
/// level.
pub(crate) fn is_ignoring_skill_effects(world: &World, oid: i32, id: i32, level: i32) -> bool {
    if !holds_effect(world, oid, |e| matches!(e, SkillEffect::ResistSkill { .. })) {
        return false;
    }
    started_skills(world, oid)
        .iter()
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::ResistSkill { skills } => Some(skills.iter()),
            _ => None,
        })
        .flatten()
        .find(|(skill_id, _)| *skill_id == id)
        .is_some_and(|&(_, l)| l < 1 || l == level)
}

pub(crate) fn can_equip_cloak(world: &World, oid: i32) -> bool {
    holds_effect(world, oid, |e| matches!(e, SkillEffect::EnableCloak))
        && started_skills(world, oid)
            .iter()
            .any(|s| s.has_effect(|e| matches!(e, SkillEffect::EnableCloak)))
}
