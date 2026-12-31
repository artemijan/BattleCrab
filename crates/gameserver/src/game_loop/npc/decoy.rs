//! Confusion Decoy's decoy — the port of `model/actor/instance/Decoy.java`
//! and the `Decoy` branch of `SummonNpc` (Salvation's Java).
//!
//! Confusion Decoy (10775, Yul Moonlight Sentinel) summons Decoy 13328. The
//! decoy:
//! - is described with its owner's `CharInfo` under its own object id,
//!   position and heading (`CharInfo(Decoy)`), so it looks like the owner;
//! - casts its template's `decoy_skill` 100 ms after the spawn, then
//!   `cast_time − 100 ms` later, then every `skill_delay`;
//! - when aggressive (`SummonNpc`'s `aggressive`, default true; no dist skill
//!   sets it) casts Decoy Provocation 5272 at itself every 5 s from 2 s on
//!   (`HateSpam`), at level `displayId − 13070` capped at the skill's top;
//! - is attackable by whoever may attack its owner, and acts as its owner
//!   (`SummonerRef`);
//! - goes after `despawnDelay`, or 20 s without one (`unSummon` → `decayMe`
//!   unless it is dead).

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::{InstanceId, Position};
use data::model::components::summons::Decoy;
use data::model::ticks::ms_to_ticks;

/// `HateSpam`'s skill.
const HATE_SPAM_SKILL: i32 = 5272;
/// `_decoyLifeTask` without a `despawnDelay`.
const DEFAULT_LIFE_MS: i32 = 20_000;

/// `SummonNpc`'s `case "Decoy"`: the decoy at the point, facing as its owner
/// does, in the owner's instance.
pub(crate) fn summon(
    world: &mut World,
    owner: i32,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    despawn_ms: i32,
) {
    let heading = world
        .objects
        .get_component::<Position>(&owner)
        .map_or(0, |p| p.heading);
    let Some(template) = world.data.npc_data.get(npc_id) else {
        return;
    };
    let decoy_skill = template.ai_skill_params.contains_key("decoy_skill");
    let Some(oid) = super::spawn::spawn_summoned_npc_at(world, npc_id, (x, y, z), heading, owner)
    else {
        return;
    };
    let life_ms = if despawn_ms > 0 {
        despawn_ms
    } else {
        DEFAULT_LIFE_MS
    };
    let decoy = Decoy {
        owner,
        expires_tick: world.tick + ms_to_ticks(life_ms),
        next_skill_tick: decoy_skill.then(|| world.tick + ms_to_ticks(100)),
        skill_casts: 0,
        next_hate_tick: Some(world.tick + ms_to_ticks(2000)),
    };
    world.objects.add_components(&oid, decoy);
    let instance = helpers::instance_of(world, owner);
    if instance != 0 {
        world.objects.add_components(&oid, InstanceId(instance));
        world.instances.record_npc(instance, oid);
    }
    super::introduce_npc(world, oid);
    schedule_next(world, oid, &decoy);
}

pub(crate) fn owner_of(world: &World, oid: i32) -> Option<i32> {
    world.objects.get_component::<Decoy>(&oid).map(|d| d.owner)
}

/// The decoy's `CharInfo`: its owner's record under the decoy's object id,
/// position and heading.
pub(crate) fn char_info_bytes(world: &World, oid: i32) -> Option<bytes::Bytes> {
    let owner = owner_of(world, oid)?;
    let pos = *world.objects.get_component::<Position>(&oid)?;
    crate::game_loop::space::visibility::char_info_bytes_shown_as(world, owner, oid, pos)
}

/// The decoy's next due step.
pub(crate) fn handle_tick(world: &mut World, oid: i32) {
    let Some(mut d) = world.objects.get_component::<Decoy>(&oid).copied() else {
        return;
    };
    if world.tick >= d.expires_tick {
        unsummon(world, oid);
        return;
    }
    // `doDie` → `unSummon`: the tasks stop; the corpse decays as any does.
    if helpers::is_dead(world, oid) {
        return;
    }
    if d.next_skill_tick.is_some_and(|t| t <= world.tick) {
        cast_template_skill(world, oid, "decoy_skill");
        let template = super::npc_template(world, oid);
        let wait_ms = if d.skill_casts == 0 {
            template.map_or(4900, |t| {
                (t.ai_param_f64("cast_time", 5.0) * 1000.0).to_i32() - 100
            })
        } else {
            template.map_or(2000, |t| {
                (t.ai_param_f64("skill_delay", 2.0) * 1000.0).to_i32()
            })
        };
        d.skill_casts += 1;
        d.next_skill_tick = Some(world.tick + ms_to_ticks(wait_ms.max(100)));
    }
    if d.next_hate_tick.is_some_and(|t| t <= world.tick) {
        let level = super::npc_template(world, oid).map_or(0, |t| {
            (t.display_id - 13070).min(world.data.skill_data.max_level(HATE_SPAM_SKILL))
        });
        // `_player.setTarget(_player); _player.doCast(_skill)`.
        crate::game_loop::combat::target::set_ref(world, oid, Some(oid));
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, HATE_SPAM_SKILL, level) {
            super::cast::start_cast(world, oid, oid, &skill);
        }
        d.next_hate_tick = Some(world.tick + ms_to_ticks(5000));
    }
    if let Some(stored) = world.objects.get_component_mut::<Decoy>(&oid) {
        *stored = d;
    }
    schedule_next(world, oid, &d);
}

/// `doCast(skill)` of a `<parameters>` skill, at itself (the decoy skills are
/// `SELF` + `POINT_BLANK`).
fn cast_template_skill(world: &mut World, oid: i32, param: &str) {
    let Some((id, level)) =
        super::npc_template(world, oid).and_then(|t| t.ai_skill_params.get(param).copied())
    else {
        return;
    };
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
        super::cast::start_cast(world, oid, oid, &skill);
    }
}

fn schedule_next(world: &mut World, oid: i32, d: &Decoy) {
    let next = [d.next_skill_tick, d.next_hate_tick]
        .into_iter()
        .flatten()
        .fold(d.expires_tick, u64::min);
    world
        .scheduler
        .schedule(next, ScheduledTask::DecoyTick { npc_oid: oid });
}

/// `Decoy.unSummon`: the tasks stop, and a live decoy leaves the world.
pub(crate) fn unsummon(world: &mut World, oid: i32) {
    if world.objects.has_component::<Decoy>(&oid) && !helpers::is_dead(world, oid) {
        super::death::despawn_npc_by_oid(world, oid);
    }
}
