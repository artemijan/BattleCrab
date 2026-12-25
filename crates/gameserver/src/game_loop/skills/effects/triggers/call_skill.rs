//! `CallSkill` and the trigger cast: calling a skill at the effected, the
//! `onActionTime` callers (synergy included), and `BlockSkill`'s use gate.

use super::started_skills;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

/// `CallSkill.instant` — trigger-cast another skill at the effected.
///
/// A called skill with a `hitTime` plays its animation now and lands that long
/// after (`ThreadPool.schedule(() -> triggerCast(...), hitTime)`); one without
/// lands at once.
#[allow(clippy::too_many_arguments)]
pub(in crate::game_loop::skills::effects) fn call_skill(
    world: &mut World,
    effector: i32,
    effected: i32,
    skill: &Skill,
    skill_id: i32,
    skill_level: i32,
    skill_level_scale_to: i32,
    chance: i32,
) {
    if chance < 100 && world.roll(100) > chance {
        return;
    }
    let called = if skill_level_scale_to <= 0 {
        if skill_level == 0 {
            // Mobius: "Use 0 to trigger max effector learned skill level."
            let Some(known) = learned_level(world, effector, skill_id).filter(|&l| l > 0) else {
                return;
            };
            skill_by_id(world, skill_id, known)
        } else {
            skill_by_id(world, skill_id, skill_level)
        }
    } else {
        match crate::game_loop::skills::effects::maybe_buff_level(world, effected, skill_id) {
            Some(have) => skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1)),
            None => skill_by_id(world, skill_id, skill_level),
        }
    };
    let Some(called) = called else {
        return;
    };
    // "Prevent infinite loop."
    if skill.id == called.id && skill.level == called.level {
        return;
    }
    if called.hit_time > 0 {
        if crate::game_loop::skills::cast::is_skill_disabled(world, effector, &called) {
            return;
        }
        if let (Some(from), Some(to)) = (
            crate::game_loop::space::position::maybe_position(world, effector),
            crate::game_loop::space::position::maybe_position(world, effected),
        ) {
            // `new MagicSkillUse(effector, effected, displayId, level,
            // hitTime, 0)`.
            let pkt = network::server_packets::magic_skill_use_raw(
                (effector, from.x, from.y, from.z),
                (effected, to.x, to.y, to.z),
                called.id,
                called.level,
                called.hit_time,
                0,
                crate::game_loop::skills::cast::skill_world_position(world, effector),
            );
            crate::game_loop::net::broadcast::broadcast_including_self(world, effector, &pkt);
        }
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(called.hit_time),
            crate::game_loop::scheduler::ScheduledTask::CallSkillCast {
                caster: effector,
                target: effected,
                skill_id: called.id,
                skill_level: called.level,
            },
        );
    } else {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, called);
    }
}

/// The `CallSkill` cast that waited out its `hitTime`.
pub(crate) fn handle_call_skill_cast(
    world: &mut World,
    caster: i32,
    target: i32,
    skill_id: i32,
    skill_level: i32,
) {
    if let Some(skill) = skill_by_id(world, skill_id, skill_level) {
        crate::game_loop::skills::cast::trigger_cast(world, caster, target, skill);
    }
}

/// `Creature.getSkillLevel(id)` — a player's known level, or the level on an
/// NPC's template skill list.
fn learned_level(world: &World, oid: i32, skill_id: i32) -> Option<i32> {
    if world.objects.has_component::<Player>(&oid) {
        return crate::game_loop::skills::cast::known_skill_level(world, oid, skill_id);
    }
    crate::game_loop::npc::npc_template(world, oid)?
        .skill_list
        .iter()
        .find(|&&(id, _)| id == skill_id)
        .map(|&(_, level)| level)
}

/// `CallSkillOnActionTime.onActionTime` — one pulse of an aura toggle.
///
/// A synergy (`A6`) pulse first lands on the effector itself. Then, for every
/// creature within the pulsed skill's `affectRange` of the effector, Java
/// resolves that skill's own `targetType` against the creature
/// (`getTarget(effector, c, false, false, false)`) and `triggerCast`s at
/// whatever it yields — which expands the skill's affect scope around that
/// target. Nothing is deduplicated: a party-scope aura is re-applied once per
/// nearby creature, which is what keeps it refreshed, and a debuff aura rolls
/// to land once per attempt.
pub(crate) fn call_skill_on_action_time(
    world: &mut World,
    effector_oid: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
) {
    // `SkillHolder(skillId, skillLevel, skillSubLevel).getSkill()`: an
    // enchanted aura pulses the enchanted pulse.
    let Some(trigger) = skill_variant(world, skill_id, skill_level, skill_sub_level) else {
        return;
    };
    if trigger.synergy {
        apply_skill_effects(world, effector_oid, effector_oid, &trigger);
    }
    let range = trigger.affect_range as f64;
    let nearby: Vec<i32> =
        crate::game_loop::space::visibility::visible_creatures(world, effector_oid)
            .into_iter()
            .filter(|&c| {
                crate::game_loop::space::distance::distance_3d(world, effector_oid, c)
                    .is_some_and(|d| d <= range)
            })
            .collect();
    for creature in nearby {
        let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            effector_oid,
            creature,
            trigger.target_type,
            &trigger,
            false,
        ) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast(world, effector_oid, target, trigger.clone());
    }
}

/// `BlockSkill`'s `ON_CREATURE_SKILL_USE` listener: a cast whose magic type
/// or skill id is on any started `BlockSkill`'s lists terminates in
/// `checkUseConditions` (bare `ActionFailed`). Java only fires the event from
/// `checkUseConditions`, so trigger casts, which skip it, pass.
pub(crate) fn skill_use_blocked(world: &World, caster: i32, skill: &Skill) -> bool {
    started_skills(world, caster)
        .iter()
        .flat_map(|s| s.effects.iter())
        .any(|e| match e {
            SkillEffect::BlockSkill {
                magic_types,
                skill_ids,
            } => magic_types.contains(&skill.magic_type) || skill_ids.contains(&skill.id),
            _ => false,
        })
}

/// `isAffected(EffectFlag.CHEAPSHOT)`, over the bearer's buffs and started
/// passives (Silent Mind 946 is a passive, whose flags no buff carries).
pub(crate) fn is_cheap_shot(world: &World, oid: i32) -> bool {
    started_skills(world, oid).iter().any(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CheapShot))
    })
}

/// Java `SkillData.getSkill(id, level, subLevel)`: the exact skill, else the
/// highest level when `level` is past it, else nothing.
pub(super) fn skill_variant(world: &World, id: i32, level: i32, sub_level: i32) -> Option<Skill> {
    let data = &world.data.skill_data;
    if let Some(s) = data.get_enchanted(id, level, sub_level) {
        return Some(s.clone());
    }
    let max = data.max_level(id);
    (max > 0 && level > max)
        .then(|| data.get(id, max).cloned())
        .flatten()
}

/// `TriggerSkill.instant`.
pub(crate) fn trigger_skill(
    world: &mut World,
    effector: i32,
    effected: i32,
    skill: &Skill,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkill {
        skill: (id, level),
        target_type,
        adjust_level,
    } = effect
    else {
        return;
    };
    if !world.objects.has_component::<Player>(&effector) {
        return;
    }
    let gate = if adjust_level {
        skill_variant(world, id, skill.level, skill.sub_level)
    } else {
        skill_variant(world, id, level, 0)
    };
    let Some(gate) = gate else {
        return;
    };
    if crate::game_loop::skills::cast::resolve_handler_target(
        world,
        effector,
        effected,
        target_type,
        &gate,
        false,
    )
    .is_none()
    {
        return;
    }
    // Java resolves the target and the adjusted level, then casts the plain
    // `_skill.getSkill()` on the effected regardless.
    if let Some(cast) = skill_variant(world, id, level, 0) {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, cast);
    }
}

/// `Synergy.onActionTime` — the song/dance combo aura. Returns Java's
/// `onActionTime` result: `false` (which retires a toggle) only for a dead
/// effector; every other path returns `skill.isToggle()`.
///
/// Every `required_slots` abnormal must be on the effector, else nothing
/// happens this tick. Then the `optional_slots` it carries are counted: below
/// `min_slot` the party buff is stopped on the effector; otherwise the party
/// buff at level `min(count − 1, skill_level_scale_to)` is resolved against
/// its own target type, and if the effector already holds a buff of that
/// abnormal type at a **different** abnormal level than `count − 1`, the
/// party buff is stopped instead of recast — the next tick casts the new
/// level. (Java compares against `count − 1`, not the capped level, kept.)
#[allow(clippy::too_many_arguments)]
pub(crate) fn synergy_tick(
    world: &mut World,
    effector: i32,
    effected: i32,
    required_slots: &[String],
    optional_slots: &[String],
    party_buff_skill_id: i32,
    skill_level_scale_to: i32,
    min_slot: i32,
) -> bool {
    if crate::game_loop::helpers::is_dead(world, effector) {
        return false;
    }
    let has = |world: &World, slot: &String| {
        crate::game_loop::skills::effects::damage::has_any_abnormal(
            world,
            effector,
            std::slice::from_ref(slot),
        )
    };
    if !required_slots.iter().all(|s| has(world, s)) {
        return true;
    }
    let count = optional_slots.iter().filter(|s| has(world, s)).count() as i32;
    if count < min_slot {
        crate::game_loop::skills::effects::handle_buff_expire(world, effector, party_buff_skill_id);
        return true;
    }
    let level = (count - 1).min(skill_level_scale_to);
    let Some(party_buff) = skill_by_id(world, party_buff_skill_id, level) else {
        return true;
    };
    let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        effector,
        effected,
        party_buff.target_type,
        &party_buff,
        false,
    )
    .filter(|&t| crate::game_loop::npc::is_creature(world, t)) else {
        return true;
    };
    let current_level = world
        .objects
        .get_component::<Buffs>(&effector)
        .and_then(|b| {
            b.0.iter()
                .find(|x| x.abnormal_type == party_buff.abnormal_type)
                .map(|x| x.abnormal_level)
        });
    if current_level.is_some_and(|l| l != count - 1) {
        crate::game_loop::skills::effects::handle_buff_expire(world, effector, party_buff_skill_id);
    } else {
        crate::game_loop::skills::cast::trigger_cast(world, effector, target, party_buff);
    }
    true
}
