//! Listeners and flags of started effects: `AbsorbDamage`, `CheatDeath`,
//! `ResistSkill` and `EnableCloak`.

use super::{holds_effect, started_skills};
use crate::game_loop::combat::DamageHit;
use crate::game_loop::world::World;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

/// `AbsorbDamage.onStart` — fill the bearer's holder for the mode.
///
/// Java's `onExit` drops the holders again; here the listener goes with the
/// buff and the next `onStart` rewrites them, so nothing reads a stale one.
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

/// The overriding listeners of `OnCreatureDamageReceived`, in the order the
/// buffs started: each sees the event's own damage, and the last override is
/// the damage that goes on (`EventDispatcher` keeps a later result only when
/// it overrides). `AbsorbDamage` always overrides and skips DoT ticks;
/// `SphericBarrier` overrides to 0 only for an attacker beyond its range.
/// `None` when nothing overrode.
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

/// The `CheatDeath` listener `PlayerStatus.reduceHp` asks for before a lethal
/// blow lands: present, and the bearer is under neither `BLOCK_RESURRECTION`
/// nor `RESIST_CHEAT_DEATH`.
pub(crate) fn can_cheat_death(world: &World, player: i32) -> bool {
    started_skills(world, player).iter().any(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CheatDeath { .. }))
    }) && !crate::game_loop::skills::effects::damage::has_any_abnormal(
        world,
        player,
        &[
            "BLOCK_RESURRECTION".to_string(),
            "RESIST_CHEAT_DEATH".to_string(),
        ],
    )
}

/// `CheatDeath.onPlayerCheatDeath` for every listener on the player.
///
/// J: Java's percent legs divide two ints (`_hpPercent / 100`), so anything
/// under 100 sets the pool to 0 — the Phoenix Cubic's rebirth (10042, 70 %)
/// would bring its owner back with no HP, MP or CP. The port takes the share
/// Java means: `max × pct / 100`.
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
        // `getMaxRecoverable*`.
        let (max_hp, max_mp) = world
            .objects
            .get_component::<Vitals>(&player)
            .map_or((0.0, 0.0), |v| (f64::from(v.max_hp), f64::from(v.max_mp)));
        let max_cp = world
            .objects
            .get_component::<data::model::components::stats::PlayerVitals>(&player)
            .map_or(0.0, |p| f64::from(p.max_cp));
        let max_hp = crate::game_loop::skills::effects::max_recoverable(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableHp,
            max_hp,
        );
        let max_cp = crate::game_loop::skills::effects::max_recoverable(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableCp,
            max_cp,
        );
        let max_mp = crate::game_loop::skills::effects::max_recoverable(
            world,
            player,
            data::model::stats::Stat::MaxRecoverableMp,
            max_mp,
        );
        let share =
            |max: f64, pct: i32, floor: i32| (pct > floor).then(|| max * f64::from(pct) / 100.0);
        set(
            world,
            share(max_hp, hp_percent, 0),
            share(max_mp, mp_percent, -1),
            share(max_cp, cp_percent, -1),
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
    // The damage path that asked broadcasts the pools once this returns.
}

/// `Creature.isIgnoringSkillEffects(id, level)`, built from the started
/// `ResistSkill` holders: `applyEffects` lands nothing at all — instant,
/// continuous or self — from a resisted skill. Java keys the holders by skill
/// id and keeps the **first** holder's level (a second `ResistSkill` naming
/// the same id only bumps a refcount), and a level below 1 matches any level.
pub(crate) fn is_ignoring_skill_effects(world: &World, oid: i32, id: i32, level: i32) -> bool {
    // Runs on every skill application: skip the build for the usual creature
    // with no `ResistSkill` at all.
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

/// `PlayerStat.canEquipCloak()`: the cloak slot is open while an
/// `EnableCloak` is started on the player — in practice an armor-set passive
/// whose set is worn.
///
/// F30: Java keeps one boolean that each `EnableCloak` sets on start and
/// clears on exit, so when two carriers overlap the first to end shuts the
/// slot under the other. The port asks whether any carrier is still started.
///
/// Java answers `true` before `hasEnteredWorld()`, so the login restore keeps
/// a worn cloak; the port checks item conditions only on equip and in the
/// restriction sweep, neither of which runs during the restore.
pub(crate) fn can_equip_cloak(world: &World, oid: i32) -> bool {
    holds_effect(world, oid, |e| matches!(e, SkillEffect::EnableCloak))
        && started_skills(world, oid).iter().any(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::EnableCloak))
        })
}
