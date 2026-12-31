use super::lifecycle::{activate_on_target, apply_self_effects};
use super::reuse::{disable_skill, is_skill_disabled};
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::conditions;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model::components::combat::Casting;
use data::model::skill::Skill;
use data::model::skill::target::OperateType;
use network::server_packets;
use std::collections::VecDeque;

/// Ignores the skill's `targetType`: `target` is used as given.
pub(crate) fn trigger_cast(world: &mut World, caster_oid: i32, target_oid: i32, skill: Skill) {
    enqueue(world, caster_oid, target_oid, skill, true);
}

/// The fired skill resolves its own `targetType` against the caster's
/// selection; `target` only names the queue it waits in.
pub(crate) fn trigger_cast_at_own_target(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: Skill,
) {
    enqueue(world, caster_oid, target_oid, skill, false);
}

/// A trigger set off by a trigger on the same object runs after it, not inside
/// it; a key present means the queue is draining.
fn enqueue(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: Skill,
    ignore_target_type: bool,
) {
    if let Some(queue) = world.trigger_casts.get_mut(&target_oid) {
        queue.push_back((caster_oid, skill, ignore_target_type));
        return;
    }
    world.trigger_casts.insert(target_oid, VecDeque::default());
    let mut next = Some((caster_oid, skill, ignore_target_type));
    while let Some((caster_oid, skill, ignore_target_type)) = next {
        run(world, caster_oid, target_oid, &skill, ignore_target_type);
        next = world
            .trigger_casts
            .get_mut(&target_oid)
            .and_then(std::collections::VecDeque::pop_front);
    }
    world.trigger_casts.remove(&target_oid);
}

fn run(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    ignore_target_type: bool,
) {
    if maybe_position(world, caster_oid).is_none() {
        return;
    }
    if let Err(refusal) = conditions::check_cast(world, caster_oid, skill, target_oid) {
        if let Some(client_id) = helpers::client_for_player(world, caster_oid) {
            conditions::send_refusal_lines(
                world, client_id, caster_oid, skill, target_oid, &refusal,
            );
        }
        return;
    }
    if is_skill_disabled(world, caster_oid, skill) {
        return;
    }
    // The raw reuse delay: no reuse stats, no Skill Mastery, no timestamp.
    if skill.reuse_delay > 0 {
        disable_skill(world, caster_oid, skill, skill.reuse_delay);
    }

    // The reuse is already spent when this refuses.
    let mut current_target = target_oid;
    if !ignore_target_type {
        let selected = crate::game_loop::combat::target::current(world, caster_oid).unwrap_or(0);
        let Some(own) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            caster_oid,
            selected,
            skill.target_type,
            skill,
            false,
        ) else {
            return;
        };
        current_target = own;
    }

    let targets = crate::game_loop::skills::affect::targets_affected(
        world,
        caster_oid,
        current_target,
        skill,
    );
    if !skill.not_broadcastable
        && !is_channeling(world, caster_oid)
        && let Some((from, to)) = positions_of(world, caster_oid, current_target)
    {
        let pkt = server_packets::magic_skill_use_raw(
            (caster_oid, from.x, from.y, from.z),
            (current_target, to.x, to.y, to.z),
            skill.id,
            skill.level,
            0,
            0,
            crate::game_loop::skills::cast::skill_world_position(world, caster_oid),
        );
        broadcast::broadcast_including_self(world, caster_oid, &pkt);
    }

    for t in targets {
        activate_on_target(world, caster_oid, t, skill);
    }
    apply_self_effects(world, caster_oid, skill);
    crate::game_loop::skills::effects::shots::uncharge_cast_shot(world, caster_oid, skill);

    // Carries the target the trigger was aimed at, not the re-resolved one.
    crate::game_loop::skills::effects::fire_magic_type_triggers(
        world, caster_oid, target_oid, skill,
    );
}

pub(crate) fn skill_being_cast(world: &World, oid: i32) -> Option<&Skill> {
    let cast = world.comp_opt::<Casting>(oid)?;
    let skills = &world.data.skill_data;
    skills.get(cast.0.skill_id, cast.0.skill_level)
}

pub(crate) fn is_channeling(world: &World, oid: i32) -> bool {
    skill_being_cast(world, oid).is_some_and(|s| s.operate_type == OperateType::Channeling)
}
