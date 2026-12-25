//! `EffectPoint` totems (G19, PLAN_G19_SYMBOLS.md) — the seals the `SummonNpc`
//! effect drops at a ground point (Symbol of Noise, Day of Doom,
//! Anti-summoning Field). Java splits this between
//! `effecthandlers/SummonNpc.java` (the spawn) and
//! `model/actor/instance/EffectPoint.java` (the fixed-rate `union_skill` cast
//! task + the despawn schedule); both halves live here.

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;

use crate::game_loop::npc::{cast, npc_template, set_npc_title};
use data::model::ticks::ms_to_ticks;

/// The `SummonNpc` effect's `EffectPoint` branch: spawn the totem at the
/// point, link it to its owner, title it with the owner's name, and arm the
/// cast + despawn schedules from the template's `<parameters>`.
///
/// Java also `setInvul(true)`; the port's totems are unattackable already
/// (`EffectPoint` is not a monster type), so no invul flag is modeled.
pub(crate) fn spawn_effect_point(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    effect_despawn_ms: i32,
) {
    let Some(npc_oid) =
        crate::game_loop::npc::spawn::spawn_summoned_npc_at(world, npc_id, (x, y, z), 0, owner_oid)
    else {
        return;
    };
    // `effectPoint.setTitle(player.getName())` — the seal shows whose it is,
    // which is the only way a bystander can tell one totem from another.
    let owner_name = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| p.name.clone());
    if let Some(name) = owner_name {
        set_npc_title(world, npc_oid, name);
    }

    let Some(template) = world.data.npc_data.get(npc_id) else {
        return;
    };
    // `EffectPoint`'s ctor: first fire after `cast_time` (default **0.1 s**),
    // then every `skill_delay` (default 2 s) — armed only when the template
    // declares a `union_skill`.
    if template.ai_skill_params.contains_key("union_skill") {
        let cast_time_ms = (template.ai_param_f64("cast_time", 0.1) * 1000.0) as i32;
        world.scheduler.schedule(
            world.tick + ms_to_ticks(cast_time_ms),
            ScheduledTask::EffectPointCast { npc_oid },
        );
    }
    // `SummonNpc.instant`: the template's `despawn_time` wins; the effect's
    // `despawnDelay` is the fallback. (All three symbol totems declare 15 s.)
    // A totem with neither lives until something else removes it, like Java.
    let template_ms = (template.ai_param_f64("despawn_time", 0.0) * 1000.0) as i32;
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

/// `SummonNpc.instant`'s **default** branch — the plain world spawn (the
/// Holiday Trees 5560/5561, the Squash/Watermelon seeds, the death gates and
/// portals). Java: `new Spawn(template)` at the point with the summoner's
/// heading, `stopRespawn()`, `doSpawn()`, `player.addSummonedNpc(npc)`, name
/// *and* title set to the template's name, then
/// `scheduleDespawn(despawnDelay)`. `singleInstance` is handled by the caller
/// ([`crate::game_loop::skills::effects::summoning::summon_npc`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_plain_summon(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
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
        npc_id,
        (x, y, z),
        heading,
        owner_oid,
    ) else {
        return;
    };
    // `Spawn.initializeNpc`: `npc.setShowSummonAnimation(isSummonSpawn)`.
    if summon_spawn
        && let Some(npc) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        npc.show_summon_animation = true;
    }
    // `player.addSummonedNpc(npc)` — the same registry the quest engine's
    // NPC-side summons use; a corpse still counts until decay, as in Java.
    {
        use data::model::components::summons::SummonedNpcs;
        match world.objects.get_component_mut::<SummonedNpcs>(&owner_oid) {
            Some(list) => list.0.push(npc_oid),
            None => world
                .objects
                .add_components(&owner_oid, SummonedNpcs(vec![npc_oid])),
        }
    }
    // `npc.setTitle(npcTemplate.getName())` — a plain summon wears its own
    // name as its title (the name itself already defaults to the template's).
    let template_name = world.data.npc_data.get(npc_id).map(|t| t.name.clone());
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

/// One `EffectPoint` skill-task fire: `doCast(union_skill)` at itself (the
/// auras are `SELF` + `POINT_BLANK`), then re-arm at `skill_delay` — Java's
/// `scheduleAtFixedRate`, self-cancelling once the totem is dead or gone.
pub(crate) fn handle_effect_point_cast(world: &mut World, npc_oid: i32) {
    // `if (isDead() || !isSpawned()) { cancel; }`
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
                (t.ai_param_f64("skill_delay", 2.0) * 1000.0) as i32,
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

/// `Npc.scheduleDespawn` firing: remove the totem from the world. The cast
/// task dies with it (its next fire finds no living NPC).
pub(crate) fn handle_effect_point_despawn(world: &mut World, npc_oid: i32) {
    crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
}
