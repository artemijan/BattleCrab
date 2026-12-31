//! `DayNightSpawns` swaps template groups with the clock; `NoRandomActivity`
//! overrides are per NPC, since the template is shared.

use crate::game_loop::world::World;
use data::model::npc::Npc;

const DAY_NIGHT_AI: &str = "DayNightSpawns";
const DAY_GROUP: &str = "dayTime";
const NIGHT_GROUP: &str = "nightTime";

pub(crate) fn activate_at_boot(world: &mut World) {
    let night = data::model::game_time::is_night_at(world.now_millis());
    let placed = apply_phase(world, night, true);
    tracing::info!(
        "DayNightSpawns: {} phase active, {placed} NPCs placed.",
        if night { "night" } else { "day" }
    );
}

pub(crate) fn on_day_night_change(world: &mut World, night: bool) {
    let placed = apply_phase(world, night, false);
    tracing::info!(
        "DayNightSpawns: turned {}, {placed} NPCs placed.",
        if night { "night" } else { "day" }
    );
}

/// At boot the in-phase default groups already stand and are not spawned again.
fn apply_phase(world: &mut World, night: bool, boot: bool) -> usize {
    let mut placed = 0;
    let mut gone: Vec<(usize, usize)> = Vec::new();
    for spawn_idx in 0..world.data.spawn_data.spawns.len() {
        if world.data.spawn_data.spawns[spawn_idx].ai.as_deref() != Some(DAY_NIGHT_AI) {
            continue;
        }
        for group_idx in 0..world.data.spawn_data.spawns[spawn_idx].groups.len() {
            let wanted = match world.data.spawn_data.spawns[spawn_idx].groups[group_idx]
                .name
                .as_deref()
            {
                Some(NIGHT_GROUP) => night,
                Some(DAY_GROUP) => !night,
                _ => continue,
            };
            if wanted {
                if boot && group_standing(world, spawn_idx, group_idx) {
                    continue;
                }
                let fresh = spawn_group(world, spawn_idx, group_idx);
                placed += fresh.len();
                if !boot {
                    for oid in fresh {
                        crate::game_loop::npc::introduce_npc(world, oid);
                    }
                }
            } else {
                despawn_group_npcs(world, spawn_idx, group_idx);
                gone.push((spawn_idx, group_idx));
            }
        }
    }
    cancel_respawns(world, &gone);
    placed
}

pub(crate) fn spawn_group(world: &mut World, spawn_idx: usize, group_idx: usize) -> Vec<i32> {
    let mut placed = Vec::new();
    let lines = world.data.spawn_data.spawns[spawn_idx].groups[group_idx]
        .npcs
        .len();
    for npc_idx in 0..lines {
        let count = world.data.spawn_data.spawns[spawn_idx].groups[group_idx].npcs[npc_idx].count;
        for _ in 0..count {
            if let Some(oid) =
                crate::game_loop::npc::spawn::spawn_one(world, spawn_idx, group_idx, npc_idx)
            {
                placed.push(oid);
            }
        }
    }
    placed
}

fn group_standing(world: &mut World, spawn_idx: usize, group_idx: usize) -> bool {
    let mut any = false;
    world.objects.for_each_mut::<&Npc>(|npc| {
        if npc.spawn_ref.0 == spawn_idx && npc.spawn_ref.1 == group_idx {
            any = true;
        }
    });
    any
}

/// Pending respawns are called off too, or one would stack on a later phase's
/// fresh spawn.
pub(crate) fn despawn_group(world: &mut World, spawn_idx: usize, group_idx: usize) {
    despawn_group_npcs(world, spawn_idx, group_idx);
    cancel_respawns(world, &[(spawn_idx, group_idx)]);
}

/// Bumps each group's respawn generation so pending timers no-op; the queue is
/// left alone.
fn cancel_respawns(world: &mut World, groups: &[(usize, usize)]) {
    for &group in groups {
        let epoch = world.respawn_epochs.entry(group).or_insert(0);
        *epoch = epoch.wrapping_add(1);
    }
}

fn despawn_group_npcs(world: &mut World, spawn_idx: usize, group_idx: usize) {
    let mut victims: Vec<(i32, data::model::region::RegionKey)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Npc, &data::model::components::space::RegionCell)>(|(npc, region)| {
            if npc.spawn_ref.0 == spawn_idx && npc.spawn_ref.1 == group_idx {
                victims.push((npc.object_id, region.0));
            }
        });
    for (oid, region) in victims {
        crate::game_loop::npc::death::despawn_npc(world, oid, region);
    }
}

/// A scheduled respawn survives the despawn, so it is filtered when it fires.
pub(crate) fn respawn_is_in_phase(world: &World, spawn_idx: usize, group_idx: usize) -> bool {
    let Some(template) = world.data.spawn_data.spawns.get(spawn_idx) else {
        return true;
    };
    if template.ai.as_deref() != Some(DAY_NIGHT_AI) {
        return (world.script_hooks.may_stand)(world, template.name.as_deref());
    }
    let night = data::model::game_time::is_night_at(world.now_millis());
    match template
        .groups
        .get(group_idx)
        .and_then(|g| g.name.as_deref())
    {
        Some(NIGHT_GROUP) => night,
        Some(DAY_GROUP) => !night,
        _ => true,
    }
}

const NO_RANDOM_ACTIVITY_AI: &str = "NoRandomActivity";

#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct SpawnActivity {
    pub random_walk: bool,
    pub random_animation: bool,
    pub return_home: bool,
}

pub(crate) fn apply_spawn_ai(world: &mut World, npc_oid: i32, spawn_idx: usize) {
    let Some(template) = world.data.spawn_data.spawns.get(spawn_idx) else {
        return;
    };
    if template.ai.as_deref() != Some(NO_RANDOM_ACTIVITY_AI) {
        return;
    }
    let flag = |name: &str| template.parameters.get(name).is_some_and(|v| v == "true");
    let activity = SpawnActivity {
        random_walk: !flag("disableRandomWalk"),
        random_animation: !flag("disableRandomAnimation"),
        return_home: true,
    };
    world.objects.add_components(&npc_oid, activity);
}

pub(crate) fn random_walk_enabled(world: &World, npc_oid: i32, template_flag: bool) -> bool {
    world.comp_or(npc_oid, template_flag, |a: &SpawnActivity| a.random_walk)
}

pub(crate) fn random_animation_enabled(world: &World, npc_oid: i32, template_flag: bool) -> bool {
    world.comp_or(npc_oid, template_flag, |a: &SpawnActivity| {
        a.random_animation
    })
}
