//! Clone Attack's clones — the port of `SummonHallucination`, `Doppelganger`
//! and the part of `DoppelgangerAI` a clone ever runs (Salvation's Java;
//! Essence has none).
//!
//! `SummonHallucination` spawns `npcCount` clones of the caster scattered
//! around the target. Each one:
//! - looks like its summoner: `NpcInfo` carries the summoner's object id
//!   (CLONE), clan, PvP flag and team;
//! - starts with the summoner's timed buffs, each for its full duration
//!   (`BuffInfo.getAbnormalTime()` is the total, not what is left);
//! - runs to and follows its summoner (`DoppelgangerAI`'s follow controller);
//! - swings at the target once a second (`startAttackTask`), and the
//!   summoner hears the damage under the clone's name;
//! - is attackable by whoever may attack its summoner;
//! - vanishes after `despawnDelay`.
//!
//! Java bugs fixed here (docs/PLAN_SALVATION.md):
//! - **F45** `Doppelganger.doAttack` and `Trap.doAttack` call
//!   `sendDamageMessage` on top of the one `reduceCurrentHp` already sends,
//!   so every hit was announced twice. The port sends it once (traps already
//!   did).
//! - **F46** `SummonHallucination` only calls `setSummoner`, never
//!   `addSummonedNpc`, so `Player.doDie`'s "delete my Doppelgangers" loop
//!   never finds them. The port lists them, and they go when the summoner
//!   dies.
//! - **F47** "In retail, doppelgangers disappear when summoner teleports" is
//!   written as the clone's own `onTeleported`, which a clone never reaches.
//!   The port removes them when the summoner teleports.
//! - **F48** the attack task calls `doAutoAttack`, which has no range check:
//!   a clone that followed its summoner away still hit the target from up to
//!   a region off. The port swings only within the clone's attack range.
//!
//! Not modelled: the "has received damage" line to the summoner (Java sends
//! it only from the three-argument `reduceCurrentHp`, the same gap as
//! `Summon`'s), and the olympiad damage tally.

use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::combat::{AttackState, PvpState};
use crate::model::components::space::{InstanceId, Position};
use crate::model::components::summons::{Doppelganger, SummonedNpcs, SummonerRef};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `startAttackTask`'s period.
const ATTACK_PERIOD_MS: u64 = 1000;

/// `SummonHallucination.instant`.
pub(crate) fn summon(
    world: &mut World,
    caster: i32,
    target: i32,
    npc_id: i32,
    npc_count: i32,
    despawn_ms: i32,
) {
    if helpers::is_alike_dead(world, target) || npc_id <= 0 || npc_count <= 0 {
        return;
    }
    let Some(owner) = world.objects.get_component::<Player>(&caster) else {
        return;
    };
    if owner.is_mounted() {
        return;
    }
    let (clan_id, team) = (owner.clan_id, owner.team);
    if world.data.npc_data.get(npc_id).is_none() {
        return;
    }
    let Some(pos) = world.objects.get_component::<Position>(&target).copied() else {
        return;
    };
    let pvp_flag = world
        .objects
        .get_component::<PvpState>(&caster)
        .map_or(0, |s| s.flag);
    let instance = helpers::instance_of(world, caster);
    let (mut x, mut y) = (pos.x, pos.y);
    for _ in 0..npc_count {
        // Java walks each clone a step on from the last.
        x += if world.roll(2) == 0 {
            world.roll(21)
        } else {
            -world.roll(21)
        };
        y += if world.roll(2) == 0 {
            world.roll(21)
        } else {
            -world.roll(21)
        };
        let Some(oid) = super::spawn_minion_npc_at(world, npc_id, x, y, pos.z, 0) else {
            continue;
        };
        if let Some(npc) = world.objects.get_component_mut::<super::Npc>(&oid) {
            npc.clone_object_id = caster;
            npc.crest_clan_id = clan_id;
            npc.team = team;
            npc.pvp_flag = pvp_flag;
        }
        world.objects.add_components(
            &oid,
            (
                Doppelganger {
                    owner: caster,
                    target: Some(target),
                    expires_tick: world.tick + ms_to_ticks(despawn_ms.max(0) as u64),
                },
                SummonerRef(caster),
            ),
        );
        if instance != 0 {
            world.objects.add_components(&oid, InstanceId(instance));
            world.instances.record_npc(instance, oid);
        }
        // F46: listed, so the summoner's death finds it.
        match world.objects.get_component_mut::<SummonedNpcs>(&caster) {
            Some(list) => list.0.push(oid),
            None => world
                .objects
                .add_components(&caster, SummonedNpcs(vec![oid])),
        }
        copy_buffs(world, caster, oid);
        super::introduce_npc(world, oid);
        // `followSummoner(true)`: run to the summoner.
        super::ai::set_running(world, oid);
        super::ai::follow::start_follow(world, oid, caster);
        world.scheduler.schedule(
            world.tick + ms_to_ticks(ATTACK_PERIOD_MS),
            ScheduledTask::DoppelgangerTick { npc_oid: oid },
        );
    }
}

/// `Doppelganger.onSpawn`: every summoner buff with a duration, cast by the
/// summoner, for that buff's whole duration.
fn copy_buffs(world: &mut World, owner: i32, clone: i32) {
    let buffs: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&owner)
        .map(|b| {
            b.0.iter()
                .filter(|x| x.abnormal_time > 0)
                .map(|x| (x.skill_id, x.skill_level, x.abnormal_time))
                .collect()
        })
        .unwrap_or_default();
    for (id, level, secs) in buffs {
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
            crate::game_loop::skills::effects::apply_continuous_effects(
                world,
                owner,
                clone,
                &skill,
                Some(secs),
            );
        }
    }
}

pub(crate) fn is_doppelganger(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Doppelganger>(&oid)
}

/// The summoner of a clone.
pub(crate) fn owner_of(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Doppelganger>(&oid)
        .map(|d| d.owner)
}

/// One second of a clone: gone once its time is up, else one swing.
pub(crate) fn handle_tick(world: &mut World, npc_oid: i32) {
    let Some(d) = world
        .objects
        .get_component::<Doppelganger>(&npc_oid)
        .copied()
    else {
        return;
    };
    if world.tick >= d.expires_tick {
        remove(world, npc_oid);
        return;
    }
    if let Some(target) = d.target {
        attack(world, npc_oid, target);
    }
    let next = (world.tick + ms_to_ticks(ATTACK_PERIOD_MS)).min(d.expires_tick);
    world
        .scheduler
        .schedule(next, ScheduledTask::DoppelgangerTick { npc_oid });
}

/// `thinkCombat` → `doAutoAttack(_attackTarget)`, as far as a clone gets
/// through it.
fn attack(world: &mut World, clone: i32, target: i32) {
    if helpers::is_alike_dead(world, clone) {
        return;
    }
    // `target.isTargetable()`.
    if let Some(t) = super::npc_template(world, target)
        && !t.targetable
    {
        return;
    }
    // `isAttackDisabled()`: mid-swing, or stunned/asleep/paralysed.
    let swinging = world
        .objects
        .get_component::<AttackState>(&clone)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    if swinging || crate::game_loop::abnormal::is_blocked_from_actions(world, clone) {
        return;
    }
    // A dead target or one out of the surrounding regions sends the clone
    // back to following (`setIntention(ACTIVE)` → FOLLOW), which it already is.
    if helpers::is_alike_dead(world, target) || !surrounding(world, clone, target) {
        return;
    }
    // `asPlayer()` is the summoner: a player target in a peace zone is left
    // alone.
    if world.objects.has_component::<Player>(&target) && in_peace(world, clone, target) {
        return;
    }
    // F48: only within reach.
    let (Some(me), Some(them)) = (
        crate::game_loop::combat::combatant(world, clone),
        crate::game_loop::combat::combatant(world, target),
    ) else {
        return;
    };
    let (dx, dy) = (f64::from(them.x - me.x), f64::from(them.y - me.y));
    let reach = f64::from(me.atk_range) + me.collision_radius + them.collision_radius;
    if (dx * dx + dy * dy).sqrt() > reach {
        return;
    }
    crate::game_loop::combat::do_auto_attack(world, clone, target);
}

/// `isInSurroundingRegion`: adjacent region cells, same instance.
fn surrounding(world: &World, a: i32, b: i32) -> bool {
    let cell = |oid| crate::game_loop::space::position::region_cell_of(world, oid);
    matches!((cell(a), cell(b)), (Some(x), Some(y)) if crate::world::regions_adjacent(x, y))
        && helpers::instance_of(world, a) == helpers::instance_of(world, b)
}

/// `Creature.isInsidePeaceZone`: either side standing in one.
fn in_peace(world: &World, a: i32, b: i32) -> bool {
    [a, b].into_iter().any(|oid| {
        crate::game_loop::space::position::maybe_position(world, oid).is_some_and(|p| {
            world
                .data
                .zone_data
                .zones_at(p.x, p.y, p.z)
                .any(|z| z.kind == crate::data::zone_data::ZoneKind::Peace)
        })
    })
}

/// `Doppelganger.deleteMe`: stop the task, leave the summoner's list, go.
pub(crate) fn remove(world: &mut World, clone: i32) {
    let Some(d) = world.objects.get_component::<Doppelganger>(&clone).copied() else {
        return;
    };
    world.objects.remove_component::<Doppelganger>(&clone);
    if let Some(list) = world.objects.get_component_mut::<SummonedNpcs>(&d.owner) {
        list.0.retain(|&oid| oid != clone);
    }
    super::despawn_npc_by_oid(world, clone);
}

/// `Player.doDie`'s loop (F46), and the summoner's teleport (F47).
pub(crate) fn remove_all_of(world: &mut World, owner: i32) {
    let clones: Vec<i32> = world
        .objects
        .get_component::<SummonedNpcs>(&owner)
        .map(|l| {
            l.0.iter()
                .copied()
                .filter(|&oid| is_doppelganger(world, oid))
                .collect()
        })
        .unwrap_or_default();
    for clone in clones {
        remove(world, clone);
    }
}
