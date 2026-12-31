use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::Vitals;

use crate::game_loop::npc::{add_summoned_npc, cast, npc_template, set_npc_title};
use data::model::ticks::ms_to_ticks;

pub(crate) fn spawn_effect_point(
    world: &mut World,
    owner_oid: i32,
    template_id: i32,
    x: i32,
    y: i32,
    z: i32,
    effect_despawn_ms: i32,
) {
    let Some(npc_oid) = crate::game_loop::npc::spawn::spawn_summoned_npc_at(
        world,
        template_id,
        (x, y, z),
        0,
        owner_oid,
    ) else {
        return;
    };
    let owner_name = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| p.name.clone());
    if let Some(name) = owner_name {
        set_npc_title(world, npc_oid, name);
    }

    let Some(template) = world.data.npc_data.get(template_id) else {
        return;
    };
    // `cast_time` defaults to 0.1 s and `skill_delay` to 2 s; armed only with a
    // `union_skill`.
    if template.ai_skill_params.contains_key("union_skill") {
        let cast_time_ms = (template.ai_param_f64("cast_time", 0.1) * 1000.0).to_i32();
        world.scheduler.schedule(
            world.tick + ms_to_ticks(cast_time_ms),
            ScheduledTask::EffectPointCast { npc_oid },
        );
    }
    // The template's `despawn_time` wins over the effect's `despawnDelay`; with
    // neither the totem stays.
    let template_ms = (template.ai_param_f64("despawn_time", 0.0) * 1000.0).to_i32();
    let despawn_ms = if template_ms > 0 {
        template_ms
    } else {
        effect_despawn_ms
    };
    if despawn_ms > 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(despawn_ms),
            ScheduledTask::EffectPointDespawn { npc_oid },
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_plain_summon(
    world: &mut World,
    owner_oid: i32,
    template_id: i32,
    x: i32,
    y: i32,
    z: i32,
    despawn_ms: i32,
    summon_spawn: bool,
) {
    let heading = world
        .objects
        .get_component::<data::model::components::space::Position>(&owner_oid)
        .map_or(0, |p| p.heading);
    let Some(npc_oid) = crate::game_loop::npc::spawn::spawn_summoned_npc_at(
        world,
        template_id,
        (x, y, z),
        heading,
        owner_oid,
    ) else {
        return;
    };
    if summon_spawn
        && let Some(npc) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        npc.show_summon_animation = true;
    }
    add_summoned_npc(world, owner_oid, npc_oid);
    let template_name = world.data.npc_data.get(template_id).map(|t| t.name.clone());
    if let Some(name) = template_name {
        set_npc_title(world, npc_oid, name);
    }
    if despawn_ms > 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(despawn_ms),
            ScheduledTask::EffectPointDespawn { npc_oid },
        );
    }
}

pub(crate) fn handle_effect_point_cast(world: &mut World, npc_oid: i32) {
    let alive = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead);
    if !alive {
        return;
    }
    let Some((skill_id, skill_level, delay_ms)) = npc_template(world, npc_oid).and_then(|t| {
        t.ai_skill_params.get("union_skill").map(|&(id, lvl)| {
            (
                id,
                lvl,
                (t.ai_param_f64("skill_delay", 2.0) * 1000.0).to_i32(),
            )
        })
    }) else {
        return;
    };
    if let Some(skill) = skill_by_id(world, skill_id, skill_level) {
        cast::start_cast(world, npc_oid, npc_oid, &skill);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms.max(100)),
        ScheduledTask::EffectPointCast { npc_oid },
    );
}

pub(crate) fn handle_effect_point_despawn(world: &mut World, npc_oid: i32) {
    crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
}
