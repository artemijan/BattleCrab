//! `EffectPoint` totems (G19, PLAN_G19_SYMBOLS.md) — the seals the `SummonNpc`
//! effect drops at a ground point (Symbol of Noise, Day of Doom,
//! Anti-summoning Field). Java splits this between
//! `effecthandlers/SummonNpc.java` (the spawn) and
//! `model/actor/instance/EffectPoint.java` (the fixed-rate `union_skill` cast
//! task + the despawn schedule); both halves live here.

use crate::game_loop::skills::skill_by_id;
use crate::model::components::stats::Vitals;
use crate::model::components::summons::SummonerRef;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use crate::game_loop::npc::{cast, npc_template, set_npc_title};
use crate::game_loop::servitor;
use crate::model::skill::effects::SummonNpcOptions;
use crate::scheduler::ms_to_ticks;

/// The `SummonNpc` effect's `EffectPoint` branch: spawn the totem at the
/// point, link it to its owner, title it with the owner's name, and arm the
/// cast + despawn schedules from the template's `<parameters>`.
///
/// Java also `setInvul(true)`; the port's totems are unattackable already
/// (`EffectPoint` is not a monster type), so no invul flag is modeled.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_effect_point(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    effect_despawn_ms: i32,
    options: &SummonNpcOptions,
) {
    let Some(npc_oid) = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, 0) else {
        return;
    };
    world
        .objects
        .add_components(&npc_oid, SummonerRef(owner_oid));
    // `effectPoint.setTitle(player.getName())` — the seal shows whose it is,
    // which is the only way a bystander can tell one totem from another.
    let owner_name = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map(|p| p.name.clone());
    if let Some(name) = owner_name {
        set_npc_title(world, npc_oid, name);
    }
    arm_skill_pulse(world, npc_oid, options);
    servitor::set_recall_creature(world, owner_oid, Some(npc_oid));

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
        // The same timer takes the owner's recall creature away, whatever it
        // is by then.
        world.scheduler.schedule(
            world.tick + ms_to_ticks(despawn_ms),
            ScheduledTask::ClearRecallCreature { owner_oid },
        );
        world.scheduler.schedule(
            world.tick + ms_to_ticks(despawn_ms),
            ScheduledTask::EffectPointDespawn { npc_oid },
        );
    }
}

/// `SummonNpc.instant`'s **default** branch — the plain world spawn. The
/// reachable carriers on this dist are all item-cast: the Holiday Trees
/// 5560/5561 (skills 2137/2138 → Folk 13006/13007) and the Squash/Watermelon
/// seeds (skills 2003/2004/2508/2509/9029-9032 → the squash Monsters). Java:
/// `new Spawn(template)` at the point with the summoner's heading,
/// `stopRespawn()`, `doSpawn()`, `player.addSummonedNpc(npc)`, name *and*
/// title set to the template's name, then `scheduleDespawn(despawnDelay)`.
/// Rose Thorns and the Mother Tree also land here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_plain_summon(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    despawn_ms: i32,
    options: &SummonNpcOptions,
) {
    let heading = world
        .objects
        .get_component::<crate::model::components::space::Position>(&owner_oid)
        .map_or(0, |p| p.heading);
    let Some(npc_oid) = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, heading) else {
        return;
    };
    world
        .objects
        .add_components(&npc_oid, SummonerRef(owner_oid));
    // `player.addSummonedNpc(npc)` — the same registry the quest engine's
    // NPC-side summons use; a corpse still counts until decay, as in Java.
    {
        use crate::model::components::summons::SummonedNpcs;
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
    arm_skill_pulse(world, npc_oid, options);
    // Java sets the recall creature and, with a despawn delay, clears it again
    // straight away, so only a spawn that stays becomes one.
    servitor::set_recall_creature(world, owner_oid, (despawn_ms <= 0).then_some(npc_oid));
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
    crate::game_loop::npc::despawn_npc_by_oid(world, npc_oid);
}

/// `SummonNpc`'s `Servitor` branch, the Elemental Globe. Java builds a real
/// `Servitor` and `addServitor`s it beside any other; here it is a recall-only
/// extra servitor (see [`crate::model::components::summons::ExtraServitors`]):
/// it carries its owner as summoner and their name as title, starts full, and
/// becomes the owner's recall creature. Java's `setInvul(true)` is moot, since
/// the Globe's template is unattackable and untargetable.
pub(crate) fn spawn_recall_servitor(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    despawn_ms: i32,
    options: &SummonNpcOptions,
) {
    let Some(npc_oid) = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, 0) else {
        return;
    };
    world
        .objects
        .add_components(&npc_oid, SummonerRef(owner_oid));
    crate::game_loop::helpers::restore_hp_mp(world, npc_oid);
    {
        use crate::model::components::summons::ExtraServitors;
        match world
            .objects
            .get_component_mut::<ExtraServitors>(&owner_oid)
        {
            Some(list) => list.0.push(npc_oid),
            None => world
                .objects
                .add_components(&owner_oid, ExtraServitors(vec![npc_oid])),
        }
    }
    servitor::set_recall_creature(world, owner_oid, Some(npc_oid));
    let owner_name = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map(|p| p.name.clone());
    if let Some(name) = owner_name {
        set_npc_title(world, npc_oid, name);
    }
    arm_skill_pulse(world, npc_oid, options);
    if despawn_ms > 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(despawn_ms),
            ScheduledTask::RecallServitorUnsummon { owner_oid, npc_oid },
        );
    }
}

/// The recall servitor's despawn timer: `setRecallCreature(null)` then
/// `unSummon`. Like Java it clears the recall creature even when a newer
/// Globe has replaced this one.
pub(crate) fn handle_recall_servitor_unsummon(world: &mut World, owner_oid: i32, npc_oid: i32) {
    servitor::set_recall_creature(world, owner_oid, None);
    servitor::unsummon_extra_servitor(world, owner_oid, npc_oid);
}

/// Start `SummonNpc`'s `skillTask` when the effect lists skills: first run
/// after 1 s, then every `skillDelay`.
fn arm_skill_pulse(world: &mut World, npc_oid: i32, options: &SummonNpcOptions) {
    if options.skills.is_empty() {
        return;
    }
    world.objects.add_components(
        &npc_oid,
        crate::model::components::summons::SummonSkillPulse {
            skills: options.skills.clone(),
            delay_ms: options.skill_delay,
        },
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(1000),
        ScheduledTask::SummonSkillPulse { npc_oid },
    );
}

/// One `skillTask` run: each player within 300 of the NPC gets every listed
/// skill it lacks, or holds with less than `abnormalTime - 60` seconds left,
/// with a `MagicSkillUse` from the NPC broadcast around that player. The
/// series ends with the NPC; Java cancels it at the despawn delay, which is
/// when the NPC goes too.
pub(crate) fn handle_summon_skill_pulse(world: &mut World, npc_oid: i32) {
    use crate::model::components::summons::SummonSkillPulse;
    let Some(pulse) = world
        .objects
        .get_component::<SummonSkillPulse>(&npc_oid)
        .cloned()
    else {
        return;
    };
    if !world
        .objects
        .has_component::<crate::model::npc::Npc>(&npc_oid)
    {
        return;
    }
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, npc_oid) else {
        return;
    };
    let players: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&p| crate::geo::distance::within_3d(world, p, npc_oid, 300.0))
        .collect();
    for player in players {
        for &(skill_id, skill_level) in &pulse.skills {
            let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
                continue;
            };
            // `BuffInfo.getTime()`: the seconds left on the buff.
            let left = world
                .objects
                .get_component::<crate::model::components::skills::Buffs>(&player)
                .and_then(|b| {
                    b.0.iter()
                        .find(|e| e.skill_id == skill_id)
                        .map(|e| e.expires_at_tick)
                })
                .map(|expires| {
                    (expires.saturating_sub(world.tick) / crate::game_loop::time::TICKS_PER_SECOND)
                        as i32
                });
            if left.is_some_and(|secs| secs >= skill.abnormal_time - 60) {
                continue;
            }
            let (Some(from), Some(to)) = (
                crate::game_loop::space::position::maybe_position(world, npc_oid),
                crate::game_loop::space::position::maybe_position(world, player),
            ) else {
                continue;
            };
            let pkt = crate::network::server_packets::magic_skill_use_raw(
                (npc_oid, from.x, from.y, from.z),
                (player, to.x, to.y, to.z),
                skill_id,
                skill_level,
                0,
            );
            crate::game_loop::net::broadcast::broadcast_including_self(world, player, &pkt);
            crate::game_loop::skills::effects::apply_skill_effects(world, npc_oid, player, &skill);
        }
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(pulse.delay_ms).max(1),
        ScheduledTask::SummonSkillPulse { npc_oid },
    );
}
