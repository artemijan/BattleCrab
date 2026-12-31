use super::started_skills;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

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
            // Level 0 means the effector's own learned level.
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
    // A skill that calls itself would loop forever.
    if skill.id == called.id && skill.level == called.level {
        return;
    }
    if called.hit_time > 0 {
        if crate::game_loop::skills::cast::is_skill_disabled(world, effector, &called) {
            return;
        }
        if let Some((from, to)) =
            crate::game_loop::space::position::positions_of(world, effector, effected)
        {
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

/// Nothing is deduplicated: a party aura is re-applied once per nearby
/// creature, which keeps it refreshed, and a debuff aura rolls to land once per
/// attempt.
pub(crate) fn call_skill_on_action_time(
    world: &mut World,
    effector_oid: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
) {
    let Some(trigger) =
        crate::game_loop::skills::skill_variant(world, skill_id, skill_level, skill_sub_level)
            .cloned()
    else {
        return;
    };
    if trigger.synergy {
        apply_skill_effects(world, effector_oid, effector_oid, &trigger);
    }
    let range = f64::from(trigger.affect_range);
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

/// Trigger casts skip the use conditions, so they are not blocked.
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

/// Started passives count too: no buff carries their flags.
pub(crate) fn is_cheap_shot(world: &World, oid: i32) -> bool {
    started_skills(world, oid)
        .iter()
        .any(|s| s.has_effect(|e| matches!(e, SkillEffect::CheapShot)))
}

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
        crate::game_loop::skills::skill_variant(world, id, skill.level, skill.sub_level).cloned()
    } else {
        crate::game_loop::skills::skill_variant(world, id, level, 0).cloned()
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
    // The resolved target and adjusted level only gate the cast: the plain
    // skill is what gets cast, on the effected.
    if let Some(cast) = crate::game_loop::skills::skill_variant(world, id, level, 0).cloned() {
        crate::game_loop::skills::cast::trigger_cast(world, effector, effected, cast);
    }
}

/// The running party buff's level is compared with `count - 1`, not the capped
/// level; on a mismatch it is stopped, and the next tick casts the new one.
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
    let count = optional_slots
        .iter()
        .filter(|s| has(world, s))
        .count()
        .to_i32();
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
    let current_level = crate::game_loop::skills::abnormal::find_buff(world, effector, |b| {
        b.abnormal_type == party_buff.abnormal_type
    })
    .map(|b| b.abnormal_level);
    if current_level.is_some_and(|l| l != count - 1) {
        crate::game_loop::skills::effects::handle_buff_expire(world, effector, party_buff_skill_id);
    } else {
        crate::game_loop::skills::cast::trigger_cast(world, effector, target, party_buff);
    }
    true
}
