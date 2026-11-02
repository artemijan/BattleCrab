//! Shadows (E7): the decoy an Assassin's skills leave behind. Java splits it
//! between `effects/SummonShadow.java` (the spawn), `instance/Shadow.java`
//! (copy the owner's buffs and passives, cast Blind Shadow Strike every 2 s)
//! and `effects/ShadowBlast.java` (set it off); all of it lives here.
//!
//! A shadow is an `Attackable` with its owner as summoner: it is in the
//! owner's [`SummonedNpcs`], carries [`SummonerRef`] and is marked [`Shadow`].
//! It cannot be targeted or attacked, and it may hit any NPC. It stays put:
//! its only act is the 2 s cast, and it goes when its 10 s run out.
//!
//! Not modelled: `setShowSummonAnimation`, the owner's PvP flag and team on
//! it (the `CharInfo`-side colours), and the "has received damage" line
//! `reduceCurrentHp` sends the owner, which nothing can reach while it
//! cannot be targeted.

use crate::game_loop::helpers;
use crate::model::components::summons::{Shadow, SummonedNpcs, SummonerRef};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `Shadow`'s `skillRepeat` period (`scheduleAtFixedRate(…, 2000, 2000)`).
const CAST_PERIOD_MS: i32 = 2000;

/// Blind Shadow Strike, the skill `skillRepeat` casts.
const BLIND_SHADOW_STRIKE: i32 = 87452;

/// `Player.getSummonedNpcCount()`'s cap in `SummonShadow`.
const MAX_SUMMONED_NPCS: usize = 3;

pub(crate) fn is_shadow(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Shadow>(&oid)
}

fn summoned_npcs(world: &World, owner_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<SummonedNpcs>(&owner_oid)
        .map(|l| l.0.clone())
        .unwrap_or_default()
}

/// `SummonShadow.instant`. Java casts the effector to a player and throws for
/// anything else; here a non-player simply summons nothing.
pub(crate) fn summon_shadow(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    npc_id: i32,
    despawn_ms: i32,
) {
    if helpers::is_alike_dead(world, target_oid) || npc_id <= 0 {
        return;
    }
    let Some(mounted) = helpers::player(world, caster_oid).map(|p| p.is_mounted()) else {
        return;
    };
    if mounted || summoned_npcs(world, caster_oid).len() >= MAX_SUMMONED_NPCS {
        return;
    }
    if world.data.npc_data.get(npc_id).is_none() {
        return;
    }
    // The first summoned NPC of the same id makes way.
    if let Some(old) = summoned_npcs(world, caster_oid)
        .into_iter()
        .find(|&oid| crate::game_loop::npc::npc_id_of(world, oid) == Some(npc_id))
    {
        crate::game_loop::npc::despawn_npc_by_oid(world, old);
    }
    let Some(at) = crate::game_loop::space::position::maybe_position(world, caster_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, caster_oid);
    let npc_oid = if instance > 0 {
        crate::game_loop::space::instances::spawn_npc(
            world, instance, npc_id, at.x, at.y, at.z, at.heading,
        )
    } else {
        crate::game_loop::npc::spawn_npc_at(world, npc_id, at.x, at.y, at.z, at.heading)
    };
    let Some(npc_oid) = npc_oid else {
        return;
    };
    helpers::restore_hp_mp(world, npc_oid);
    world
        .objects
        .add_components(&npc_oid, (SummonerRef(caster_oid), Shadow));
    match world.objects.get_component_mut::<SummonedNpcs>(&caster_oid) {
        Some(list) => list.0.push(npc_oid),
        None => world
            .objects
            .add_components(&caster_oid, SummonedNpcs(vec![npc_oid])),
    }
    crate::game_loop::skills::guardian::copy_summoner_effects(world, caster_oid, npc_oid);
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, npc_oid);
    // `scheduleDespawn`.
    world.scheduler.schedule(
        world.tick + ms_to_ticks(despawn_ms),
        ScheduledTask::EffectPointDespawn { npc_oid },
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(CAST_PERIOD_MS),
        ScheduledTask::ShadowCast { npc_oid },
    );
}

/// `ScheduledTask::ShadowCast` — `skillRepeat.run`: go idle, target itself
/// and cast Blind Shadow Strike, then again 2 s later. The chain ends with
/// the shadow.
pub(crate) fn handle_shadow_cast(world: &mut World, npc_oid: i32) {
    if !is_shadow(world, npc_oid) {
        return;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(CAST_PERIOD_MS),
        ScheduledTask::ShadowCast { npc_oid },
    );
    if let Some(ai) = world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&npc_oid)
    {
        // `setIntentionIdle`: the port keeps IDLE as ACTIVE.
        ai.intention = crate::model::npc::NpcIntention::Active;
        ai.target = npc_oid;
    }
    let Some(skill) = world.data.skill_data.get(BLIND_SHADOW_STRIKE, 1).cloned() else {
        return;
    };
    crate::game_loop::npc::cast::start_cast(world, npc_oid, npc_oid, &skill);
}

/// `ShadowBlast.instant` — the first of the player's shadows with anybody in
/// reach of `skill` aborts what it casts, trigger-casts `skill` on itself and
/// is gone.
pub(crate) fn shadow_blast(world: &mut World, caster_oid: i32, skill_id: i32, skill_level: i32) {
    if !world
        .objects
        .has_component::<crate::model::Player>(&caster_oid)
    {
        return;
    }
    let Some(skill) = world.data.skill_data.get(skill_id, skill_level).cloned() else {
        return;
    };
    for summon in summoned_npcs(world, caster_oid) {
        if !is_shadow(world, summon) {
            continue;
        }
        if crate::game_loop::skills::affect::targets_affected(world, summon, summon, &skill)
            .is_empty()
        {
            continue;
        }
        crate::game_loop::skills::cast::abort_all_skill_casters(world, summon);
        crate::game_loop::skills::cast::trigger_cast(world, summon, summon, skill);
        crate::game_loop::npc::despawn_npc_by_oid(world, summon);
        break;
    }
}
