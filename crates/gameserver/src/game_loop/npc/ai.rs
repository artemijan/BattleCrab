//! `AttackableAI` (G9 slice): the 1 s think tick over monsters in active
//! regions — aggro-range scans, chasing, swinging back, drift-return.
//!
//! The 1 s period ([`NPC_THINK_PERIOD`], Java's
//! `AttackableThinkTaskManager.TASK_DELAY`) is the *idle* cadence only. Java
//! also re-enters `onEvtThink()` off the 100 ms fast paths, and so does this
//! module: [`on_npc_attack_ready`] (`EVT_READY_TO_ACT`, the swing period
//! elapsing) and [`on_npc_action_arrived`] (`ARRIVED`, the chase closing). The
//! second one is what makes a mob swing the instant it reaches its target
//! instead of standing in range for up to a second.
//!
//! Idle random walk and random social animations
//! (`RandomAnimationTaskManager`), NPC skill casting (see
//! [`super::cast`]), town-guard PK aggro, clan/faction help calls,
//! `thinkAttack`'s line-of-sight gate (a mob that cannot see its target
//! walks a geo-validated route instead of engaging), geodata-clamped
//! chasing, `checkHate` aggro decay and the teleport-home attack timeout are
//! ported.
//!
//! `thinkAttack` is now walked end to end, in Java's order: the anti-stacking
//! shuffle, the `AIType.ARCHER` kite and its flat 850 bow range, the
//! raid/minion target-chaos block, and the `checkTarget` → `targetReconsider`
//! tail. Faction calls seed hate directly (Java's `EVT_AGGRESSION`, whose
//! `Summon` leg never applies to an `Attackable` recruit), run the
//! `setRunning()` that event carries, and dispatch the
//! `OnAttackableFactionCall` script event's two listeners on this dist —
//! Queen Ant's nurses and Orfen's minions — via `on_faction_call_script`.

use crate::game_loop::time::TICKS_PER_SECOND;

use crate::game_loop::world::World;
use data::model::components::combat::Casting;
use data::model::components::space::Movement;
use data::model::components::stats::{Speeds, Vitals};
use data::model::npc::{NpcAi, NpcIntention};
use network::server_packets;

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::spawn_scripts;
use crate::game_loop::space::position::region_cell_of;

/// `AttackableThinkTaskManager.TASK_DELAY`: think once per second.
pub(crate) const NPC_THINK_PERIOD: u64 = 10;

/// `thinkAttack`: "Base bow range for NPCs" — the flat engagement range an
/// `AIType.ARCHER` mob uses instead of its template `<attack range>`.
const NPC_BOW_RANGE: i32 = 850;

/// `AttackableAI.RANDOM_WALK_RATE`: an idle mob rolls a 1-in-30 chance each
/// think (≈ once every 30 s) to wander to a new spot near its spawn.
const RANDOM_WALK_RATE: i32 = 30;

/// `Npc.MINIMUM_SOCIAL_INTERVAL` (6000 ms): floor between social broadcasts.
const SOCIAL_THROTTLE_TICKS: u64 = 60;

/// Java `WorldRegion`'s activation model, which the three `Grid*` keys are
/// entirely about.
///
/// The port used to recompute "cells adjacent to a player" every tick, with no
/// hysteresis in either direction. Java has both:
///
/// * the player's **own** region activates immediately, its **neighbours**
///   after `GridNeighborTurnOnTime` (`startActivation`);
/// * a region stays awake for `GridNeighborTurnOffTime` after the last player
///   leaves its neighbourhood (`startDeactivation`).
///
/// The turn-off half is the one with visible behaviour: without it an NPC
/// walking home after losing its target froze the instant the player moved two
/// cells away, and resumed when they came back. Java keeps it thinking for
/// another 90 seconds, which is long enough for the walk to finish.
///
/// Fx-hashed, not `RandomState`: the AI pass walks this set, and its order
/// is the order NPCs think and draw from the shared rng, so it must be the
/// same on every run.
///
/// `GridsAlwaysOn` short-circuits both timers — every region with NPCs in it is
/// active, which is what Java's `areNeighborsActive()` returns under the flag.
///
/// One Java refinement is deliberately not reproduced: `areNeighborsEmpty()`
/// checks for *objects*, not players, before deactivating. The port's
/// neighbourhood is player-derived, which is the same intent and the same
/// answer everywhere a player is what keeps a region interesting.
pub(crate) fn refresh_active_regions(
    world: &mut World,
) -> rustc_hash::FxHashSet<data::model::region::RegionKey> {
    let cfg = &world.cfg.general;
    if cfg.grids_always_on {
        return world.npc_regions.keys().collect();
    }
    let now = world.tick;
    let turn_on = (cfg.grid_neighbor_turn_on_secs.max(0) as u64) * 10;
    let turn_off = (cfg.grid_neighbor_turn_off_secs.max(0) as u64) * 10;

    // Refresh: a player's own cell is awake now, its neighbours after the
    // turn-on delay. Both keep their liveness for `turn_off` past this tick.
    let player_cells: Vec<data::model::region::RegionKey> = world.occupied_player_cells().collect();
    for cell in player_cells {
        // The 3×3×3×3 surrounding block (`WorldRegion._surroundingRegions`,
        // ±1 on x, y and the z layer), kept inside the 16 z layers as Java's
        // grid is.
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let z = cell.2 + dz;
                    if !(0..data::model::region::REGIONS_Z).contains(&z) {
                        continue;
                    }
                    let key = (cell.0 + dx, cell.1 + dy, z);
                    let own = dx == 0 && dy == 0 && dz == 0;
                    let entry = world.region_activation.entry(key).or_insert(
                        crate::game_loop::world::RegionActivation {
                            activate_at: now + turn_on,
                            active_until: now,
                        },
                    );
                    // Java schedules the neighbours and activates the
                    // player's own cell inline, so a cell already waiting out
                    // its turn-on delay wakes the moment a player steps into
                    // it.
                    if own {
                        entry.activate_at = entry.activate_at.min(now);
                    }
                    entry.active_until = now + turn_off;
                }
            }
        }
    }
    // Expire, so the map tracks the live set rather than every cell ever
    // visited. A cell that was awake and expires is `setActive(false)`.
    let gone_dark: Vec<data::model::region::RegionKey> = world
        .region_activation
        .iter()
        .filter(|(_, a)| a.active_until < now && a.activate_at <= a.active_until)
        .map(|(k, _)| *k)
        .collect();
    world.region_activation.retain(|_, a| a.active_until >= now);
    for cell in gone_dark {
        switch_ai_off(world, cell);
    }
    world
        .region_activation
        .iter()
        .filter(|(_, a)| now >= a.activate_at)
        .map(|(k, _)| *k)
        .collect()
}

/// `WorldRegion.switchAI(false)` for a region going dark: every attackable in
/// it drops its target, stops, loses its effects and its aggro list, is put
/// back on its spawn when it drifted past `MaxDriftRange`, and goes idle with
/// its attack aborted. Without it a mob left behind kept its hate, its
/// debuffs and its spot until a player came back.
fn switch_ai_off(world: &mut World, cell: data::model::region::RegionKey) {
    let npcs: Vec<i32> = world.npc_regions.get(&cell).cloned().unwrap_or_default();
    let drift = f64::from(world.cfg.npc.max_drift_range);
    for npc_oid in npcs {
        let Some((spawn, attackable)) = world
            .objects
            .get_component::<data::model::npc::Npc>(&npc_oid)
            .map(|n| (n.spawn_loc, n.attackable_ai(&world.data)))
        else {
            continue;
        };
        if !attackable
            || world
                .objects
                .get_component::<Vitals>(&npc_oid)
                .is_none_or(|v| v.dead)
        {
            continue;
        }
        // `mob.setTarget(null)` — `Attackable.setTarget(null)`, ACTIVE with it.
        hate::clear_target(world, npc_oid);
        crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
        world.objects.remove_component::<Movement>(&npc_oid);
        crate::game_loop::skills::effects::expire_active_buffs(world, npc_oid);
        hate::clear_aggro(world, npc_oid);
        if let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid)
            && f64::from(pos.x - spawn.0).hypot(f64::from(pos.y - spawn.1)) > drift
        {
            crate::game_loop::npc::relocate_npc(
                world,
                npc_oid,
                spawn.0,
                spawn.1,
                spawn.2,
                pos.heading,
            );
        }
        crate::game_loop::combat::abort_attack(world, npc_oid);
    }
}

/// One AI pass over every living monster in an active region — Java gates
/// `onEvtThink` on `WorldRegion.areNeighborsActive()`, which
/// [`refresh_active_regions`] answers.
pub(crate) fn npc_ai_tick(world: &mut World) {
    let active = refresh_active_regions(world);
    if active.is_empty() {
        return;
    }

    let candidates: Vec<i32> = active
        .iter()
        .filter_map(|region| world.npc_regions.get(region))
        .flatten()
        .copied()
        .collect();
    for npc_oid in candidates {
        let done = crate::game_loop::panic_guard::contain(
            world,
            || format!("npc_ai of npc {npc_oid}"),
            |world| {
                think(world, npc_oid);
                // The `getHating` write-backs this think's `isAutoAttackable`
                // questions owe, before the next NPC reads the lists.
                hate::settle_hate_write_backs(world);
                // Idle social animations run for every NPC in an active
                // region, not just the monster AI subtree (Java's
                // `RandomAnimationTaskManager` is independent of
                // `AttackableAI`).
                random_animation_think(world, npc_oid);
            },
        );
        if !done {
            // A think that panicked never took its own flag down.
            think::set_thinking(world, npc_oid, false);
        }
    }
}

/// `Npc.onRandomAnimation(animationId)`: a `SocialAction` broadcast, at most
/// one per `MINIMUM_SOCIAL_INTERVAL`.
pub(crate) fn on_random_animation(world: &mut World, npc_oid: i32, action_id: i32) {
    let now = world.tick;
    let throttled = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_none_or(|ai| now.saturating_sub(ai.last_social_tick) <= SOCIAL_THROTTLE_TICKS);
    if throttled {
        return;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.last_social_tick = now;
    }
    if let Some(region) = region_cell_of(world, npc_oid) {
        broadcast_near_region_in(
            world,
            region,
            instance_of(world, npc_oid),
            &server_packets::social_action(npc_oid, action_id),
        );
    }
}

/// `NpcClick`'s talk branch: `if (npc.hasRandomAnimation())
/// npc.onRandomAnimation(Rnd.get(8))`. `hasRandomAnimation` reads
/// `MaxNpcAnimation` for every NPC, monster or not.
pub(crate) fn animate_on_talk(world: &mut World, npc_oid: i32) {
    let Some(flag) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|npc| npc.random_animation(&world.data))
    else {
        return;
    };
    if world.cfg.npc.max_npc_animation > 0
        && spawn_scripts::random_animation_enabled(world, npc_oid, flag)
    {
        on_random_animation(world, npc_oid, world.draw(8));
    }
}

/// `RandomAnimationTaskManager.run`: while an NPC stands idle in an active
/// region, occasionally broadcast a `SocialAction` (idle animation 2 or 3),
/// then reschedule the next attempt a random 5–60 s out.
///
/// Timing is drawn from `world.rng` directly (not `world.roll`) so it never
/// disturbs the shared forced-roll queue combat tests depend on.
fn random_animation_think(world: &mut World, npc_oid: i32) {
    // `hasRandomAnimation`: template flag + a positive Max*Animation bound.
    // (Java also excludes `AIType.CORPSE`; that enum isn't modelled, but such
    // NPCs — chests — carry `randomAnimation="false"` in the datapack anyway.)
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
    else {
        return;
    };
    // Both flags are memoized on the core at spawn — no template lookup here.
    let attackable = npc.attackable(&world.data);
    let enabled =
        spawn_scripts::random_animation_enabled(world, npc_oid, npc.random_animation(&world.data));
    let (min_s, max_s) = if attackable {
        (
            world.cfg.npc.min_monster_animation,
            world.cfg.npc.max_monster_animation,
        )
    } else {
        (
            world.cfg.npc.min_npc_animation,
            world.cfg.npc.max_npc_animation,
        )
    };
    if !enabled || max_s <= 0 {
        return;
    }

    let now = world.tick;
    // First visit: set the initial pending time and wait (Java `add()`).
    let Some(next) = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .and_then(|ai| ai.next_animation_tick)
    else {
        let delay = animation_delay_ticks(world, min_s, max_s);
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.next_animation_tick = Some(now + delay);
        }
        return;
    };
    if now <= next {
        return;
    }

    // Due: play an animation if idle — alive, not in combat (`isInCombat()`,
    // the auto-attack flag of the attack stance), not moving and not
    // `hasBlockActions()` (stunned, asleep, paralysed) — honouring the 6 s
    // social throttle; then reschedule regardless.
    let idle = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead)
        && !crate::game_loop::combat::has_attack_stance(world, npc_oid)
        && !world.objects.has_component::<Movement>(&npc_oid)
        && !crate::game_loop::skills::abnormal::is_blocked_from_actions(world, npc_oid);
    if idle {
        on_random_animation(world, npc_oid, world.draw_range(2, 3)); // Rnd.get(2, 3)
    }
    let delay = animation_delay_ticks(world, min_s, max_s);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.next_animation_tick = Some(now + delay);
    }
}

/// `Rnd.get(min, max) * 1000` ms as ticks (inclusive of `max`).
fn animation_delay_ticks(world: &mut World, min_s: i32, max_s: i32) -> u64 {
    let secs = world.draw_range(min_s.max(0), max_s.max(min_s).max(0));
    secs as u64 * TICKS_PER_SECOND
}

/// `ScheduledTask::NpcAttackReady` — the NPC's swing period elapsed. Re-run its
/// think immediately (Java `EVT_READY_TO_ACT`) so a fast attacker keeps swinging
/// at its weapon rate instead of stalling until the next 1 s AI tick.
pub(crate) fn on_npc_attack_ready(world: &mut World, npc_oid: i32) {
    think(world, npc_oid);
}

/// `AttackableAI.onActionAttacked` → `setIntention(ATTACK, attacker)` →
/// `CreatureAI.onIntentionAttack`'s `notifyAction(THINK)`: a struck mob that
/// was not already fighting (or whose most-hated changed) thinks at once,
/// inside the blow, instead of on the next 1 s tick. `onActionThink` keeps
/// its region gate. Any other out-of-band `notifyAction(THINK)` on an NPC
/// (`stopTransformation`'s) comes here too.
pub(crate) fn on_npc_attacked_think(world: &mut World, npc_oid: i32) {
    if !region_active(world, npc_oid) {
        return;
    }
    think(world, npc_oid);
}

/// `ARRIVED_REVALIDATE` (armed 2 s into a leg over 3 s): `if
/// (_actor.isMoving())` → `onActionArrivedRevalidate` → `onActionThink`,
/// which keeps its region gate.
pub(crate) fn on_npc_arrived_revalidate(world: &mut World, npc_oid: i32) {
    if !world.objects.has_component::<Movement>(&npc_oid) || !region_active(world, npc_oid) {
        return;
    }
    think(world, npc_oid);
}

/// `notifyAction(ARRIVED)` → `CreatureAI.onActionArrived`, for both NPC
/// arrivals: the movement tick's (`visibility::movement_tick`, a leg that
/// reached its end) and `Creature.moveToLocation`'s in-place one
/// ([`on_npc_arrived_in_place`]). Returns whether the arrival ran to its
/// end, where the caller sends `ON_NPC_MOVE_FINISHED` its own way (Java
/// notifies async).
///
/// - Not while casting: `notifyAction`'s "happens e.g. from stopmove but we
///   don't process it if we're casting" skips the whole `onActionArrived`
///   (the zone revalidate, MOVE_TO → ACTIVE, the event and the think).
/// - `revalidateZone(true)`: a short walk across a zone border is not left to
///   the 100-unit filter.
/// - `moveToNextRoutePoint`: a move still on a geodata route goes on to its
///   next route point and nothing else runs; any other move still under way
///   is cancelled, without a `StopMove`. The movement tick has already
///   stepped its routes and dropped the finished move, so for its arrivals
///   this finds nothing.
/// - `clientStoppedMoving`: a `moveToPawn` offset still set (the end of a
///   direct chase leg) is zeroed and `StopMove` broadcast.
/// - MOVE_TO → ACTIVE, then the think, right away instead of at the next 1 s
///   AI period. This is what makes a mob swing the moment it closes:
///   `moveToPawn` shortens the chase destination to `range - 5`, so arrival
///   *is* "in attack range". A move issued from inside the NPC's own think
///   does not think again (`AttackableAI.onActionThink`'s `_thinking`), and
///   `onEvtThink` bails unless the NPC's region and its neighbours are
///   active.
///
/// `WalkingManager.onArrived` is the walker sweep (`walkers::walker_tick`),
/// which takes a travelling walker with no move left for arrived on the next
/// tick. J, fixed: Java's `onArrived` also runs for a walker already waiting
/// at its node (an in-place arrival while it waits) and steps its route a
/// second node on; the sweep only ends a leg it is on.
pub(crate) fn on_npc_action_arrived(world: &mut World, npc_oid: i32) -> bool {
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }
    crate::game_loop::space::zones::revalidate_npc_zone(world, npc_oid, true);
    if move_to_next_route_point(world, npc_oid) {
        return false;
    }
    crate::game_loop::space::position::client_stopped_moving(world, npc_oid);
    let thinking = match world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        Some(ai) => {
            if ai.intention == NpcIntention::MoveTo {
                ai.intention = NpcIntention::Active;
            }
            ai.thinking
        }
        None => return true,
    };
    if !thinking && region_active(world, npc_oid) {
        think(world, npc_oid);
    }
    true
}

/// `notifyAction(ARRIVED)` from `Creature.moveToLocation`'s `distance < 1`
/// / `distance - offset <= 0` gate, with no new leg: [`on_npc_action_arrived`],
/// with `ON_NPC_MOVE_FINISHED` queued, as the move may have been issued from
/// inside a script handler.
pub(crate) fn on_npc_arrived_in_place(world: &mut World, npc_oid: i32) {
    if on_npc_action_arrived(world, npc_oid) {
        world.scheduler.schedule(
            world.tick,
            crate::game_loop::scheduler::ScheduledTask::NpcMoveFinished { object_id: npc_oid },
        );
    }
}

/// `Creature.moveToNextRoutePoint` at an in-place arrival: a move on a
/// geodata route with a point left (and a mover able to move) is rewritten
/// for the next segment from where the NPC stands and announced; true then.
/// Any other move under way is dropped (`_move = null`).
fn move_to_next_route_point(world: &mut World, npc_oid: i32) -> bool {
    let on_route = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .map(|Movement(m)| m.geo_path.as_ref().is_some_and(|p| p.has_next()));
    let Some(on_route) = on_route else {
        return false;
    };
    let speed = world
        .objects
        .get_component::<Speeds>(&npc_oid)
        .map_or(0.0, Speeds::move_speed);
    let now = world.tick;
    let advanced = on_route
        && !crate::game_loop::skills::abnormal::is_movement_disabled(world, npc_oid)
        && world
            .objects
            .get_many_mut::<(&mut Movement, &mut data::model::components::space::Position)>(
                &npc_oid,
            )
            .is_some_and(|(mut m, mut pos)| {
                data::model::movement::advance_route(&mut m.0, &mut pos, speed, now)
            });
    if !advanced {
        world.objects.remove_component::<Movement>(&npc_oid);
        return false;
    }
    crate::game_loop::space::visibility::announce_route_point(world, npc_oid);
    true
}

/// `WorldRegion.areNeighborsActive()`: a region is active exactly while some
/// player's surrounding block covers it, which is the same test `npc_ai_tick` builds
/// its active set from.
pub(crate) fn region_active(world: &World, npc_oid: i32) -> bool {
    let Some(region) = region_cell_of(world, npc_oid) else {
        return false;
    };
    // Adjacency is symmetric, so "some player's surrounding block covers me" is
    // the same question as "is any player inside my own surrounding block" —
    // one index lookup over nine columns instead of a scan of every connected client. This
    // runs per NPC arrival on the 100 ms movement tick.
    world.in_game_players_visible_from(region).next().is_some()
}

pub(crate) mod faction;
pub(crate) mod follow;
pub(crate) mod friendly;
pub(crate) mod hate;
mod intentions;
pub(crate) mod movement;
pub(crate) mod perception;
pub(super) mod tactics;
mod think;

use crate::game_loop::net::broadcast::broadcast_near_region_in;
pub(crate) use faction::faction_call_on_kill;
#[cfg(test)]
pub(crate) use faction::on_faction_call_script_for_test;
use hate::{check_hate, get_hating};
pub(crate) use hate::{clear_aggro, go_calm, on_forget_object, stop_npc};
pub(crate) use intentions::{
    force_attack_target, set_active_intention, set_attack_intention, set_move_to_intention,
};
pub(crate) use movement::move_npc_to;
use movement::{chase, npc_leash_return_home};
pub(crate) use perception::notices_target;
use perception::{
    check_target, guard_aggro_scan, players_in_range_los, set_hate_for, summons_in_range_los,
    target_reconsider, target_reconsider_random,
};
use tactics::{
    ai_type_of, archer_backs_off, movement_disabled, raid_target_chaos, shuffle_off_a_stacked_mob,
};
pub(crate) use think::seed_attack;
use think::think;

/// faction call (`AttackableAI.onEvtAggression`, which calls `setRunning` in as
/// many words) and the minion assist (whose recruits reach `setRunning` via
/// their next `thinkActive`) — set the intention directly and skipped it. A
/// recruit that never flips chases at its **walk** speed, which for most mobs
/// is a fraction of its run speed: the pack answers the call for help and then
/// trails in one at a time, far behind whoever pulled it.
pub(crate) fn set_running(world: &mut World, npc_oid: i32) {
    set_gait(world, npc_oid, true);
}

/// `Creature.setRunning(boolean)` for an NPC: on a change, `ChangeMoveType`
/// when its run speed is not 0, then each viewer gets its `NpcInfo` again
/// (`ServerObjectInfo` for a speedless one). A summon's
/// `broadcastStatusUpdate` is not repeated here.
fn set_gait(world: &mut World, npc_oid: i32, running: bool) {
    let run_spd = match world.objects.get_component_mut::<Speeds>(&npc_oid) {
        Some(speeds) if speeds.running != running => {
            speeds.running = running;
            speeds.run_spd
        }
        _ => return,
    };
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    if run_spd != 0.0 {
        broadcast_near_region_in(
            world,
            region,
            instance_of(world, npc_oid),
            &server_packets::change_move_type(npc_oid, running),
        );
    }
    if crate::game_loop::servitor::owner_of(world, npc_oid).is_none() {
        crate::game_loop::npc::introduce_npc(world, npc_oid);
    }
}

/// Back to the scan loop: walking move type + Active intention (Java
/// `setIntention(AI_INTENTION_ACTIVE)` + `setWalking`). `pub(crate)` so the
/// `DeleteHate`/`DeleteHateOfMe` skill effects (`skills/effects.rs`) can
/// disengage a target's AI the same way Java's handlers do.
pub(crate) fn set_active(world: &mut World, npc_oid: i32) {
    if stand_down(world, npc_oid) {
        set_walking(world, npc_oid);
    }
}

/// [`set_active`] where Java writes `if (!isFakePlayer()) setWalking()`
/// (`Attackable.reduceHate` / `setTarget(null)`, `AttackableAI`'s attack
/// timeout): a fake player keeps running.
pub(crate) fn set_active_unless_fake(world: &mut World, npc_oid: i32) {
    if stand_down(world, npc_oid) && !crate::game_loop::npc::fake_player::is_fake(world, npc_oid) {
        set_walking(world, npc_oid);
    }
}

/// `setIntention(AI_INTENTION_ACTIVE)`: stop following, Active intention and
/// `clientStopAutoAttack`. False for an NPC with no AI.
fn stand_down(world: &mut World, npc_oid: i32) -> bool {
    follow::stop_follow(world, npc_oid);
    let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) else {
        return false;
    };
    ai.intention = NpcIntention::Active;
    // `onIntentionActive` → `clientStopAutoAttack`.
    crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
    true
}

/// `Creature.setWalking()`.
pub(crate) fn set_walking(world: &mut World, npc_oid: i32) {
    set_gait(world, npc_oid, false);
}
