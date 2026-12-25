//! NPC walking routes — port of `WalkingManager` + `WalkInfo.calculateNextNode`.
//!
//! 13 routes on this dist drive 13 town NPCs: Giran's porters and scribes on
//! their circuits, the running boy, and Gordon on a 67-node patrol. They spawn
//! from `TownNpcWalkers.xml` and, until now, stood still.
//!
//! **Shape difference from Java.** Java hangs a `ScheduledFuture` off each
//! arrival and keeps a per-NPC `WalkInfo` in a manager map. The port keeps the
//! state on the NPC as a component and drives it from a sweep every tick, so
//! the next leg starts when Java's `ArrivedTask` would. The state machine is
//! the two phases Java's arrive-task implies:
//!
//! - **Travelling** — a `Movement` is in flight. When it disappears the NPC has
//!   arrived, so bank the node's `delay` and switch to waiting.
//! - **Waiting** — once the delay elapses, advance to the next node and walk.

use crate::data::route_data::RepeatStyle;
use crate::game_loop::helpers::is_dead;
use crate::model::components::space::Movement;
use crate::model::npc::{NpcAi, NpcIntention};
use crate::world::World;

/// The sweep runs every tick: Java's `ArrivedTask` fires 100 ms plus the
/// node's delay after the arrival, which a one-second sweep rounded up by
/// as much as a second at each node.
pub(crate) const WALKER_PERIOD: u64 = 1;

/// `startMoving`'s 10 s retry for a busy NPC, and the walk check task's
/// period, which re-sends a walker that stopped short of its node.
const WALK_CHECK_MS: u64 = 10_000;

/// `WalkingManager.onArrived`'s "really arrived" radius (2D).
const NODE_ARRIVAL_RADIUS: f64 = 10.0;

/// `ScheduledTask::WalkerStart`: `startMoving`'s retry, unless the NPC has
/// died, gone, or got onto a route meanwhile.
pub(crate) fn handle_walker_start(world: &mut World, npc_oid: i32, route_idx: usize) {
    if world
        .objects
        .has_component::<crate::model::npc::Npc>(&npc_oid)
        && !world.objects.has_component::<WalkState>(&npc_oid)
    {
        begin(world, npc_oid, route_idx);
    }
}

/// Where an NPC is along its route (Java `WalkInfo`).
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct WalkState {
    pub route_idx: usize,
    /// Index of the node the NPC is at (waiting) or heading to (travelling).
    pub node: usize,
    /// `WalkInfo._forward` — only meaningful for `GoBack` routes.
    pub forward: bool,
    /// True while a `Movement` should be in flight.
    pub travelling: bool,
    /// Absolute tick the node's `delay` expires at.
    pub resume_at: u64,
    /// `WalkInfo._stoppedByAttack`: a fight keeps the NPC from its way to
    /// `node`.
    pub fought: bool,
}

/// `WalkingManager.onSpawn`: start the route a target names for this NPC id
/// at its spawn point. Called from the spawn path, next to the minion hook.
pub(crate) fn on_npc_spawn(world: &mut World, npc_oid: i32, npc_id: i32) {
    let Some(spawn_loc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .map(|n| n.spawn_loc)
    else {
        return;
    };
    let Some((route_idx, _)) = world.data.routes.route_for_spawn(npc_id, spawn_loc) else {
        return;
    };
    begin(world, npc_oid, route_idx);
}

/// `WalkingManager.startMoving(npc, routeName)`: off along the route; an NPC
/// already on a route goes on with the one it has, whatever is named (Java's
/// "resume" branch).
pub(crate) fn start_route(world: &mut World, npc_oid: i32, route: &str) {
    let Some(route_idx) = world
        .data
        .routes
        .routes
        .iter()
        .position(|r| r.name == route)
    else {
        tracing::warn!("Walking route {route} does not exist.");
        return;
    };
    if let Some(state) = world.objects.get_component::<WalkState>(&npc_oid).copied() {
        // A walker waiting out a node's delay is `blocked`; one travelling
        // is sent on to its node again.
        if state.travelling {
            go_to_node(world, npc_oid, state.route_idx, state.node);
        }
        return;
    }
    begin(world, npc_oid, route_idx);
}

/// `startMoving`'s new walk: the first node, or the second when the NPC
/// already stands on the first ("adjust next waypoint, if NPC spawns at first
/// waypoint"); an NPC more than 3000 from it is teleported there; then it
/// walks (or runs) to it at once.
fn begin(world: &mut World, npc_oid: i32, route_idx: usize) {
    if is_dead(world, npc_oid) {
        return;
    }
    // "only if not already moved / not engaged in battle": an NPC whose
    // intention is not ACTIVE (or IDLE) tries again 10 s later.
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention != NpcIntention::Active)
    {
        world.scheduler.schedule(
            world.tick + crate::model::ticks::ms_to_ticks(WALK_CHECK_MS),
            crate::scheduler::ScheduledTask::WalkerStart { npc_oid, route_idx },
        );
        return;
    }
    let Some(route) = world.data.routes.get(route_idx) else {
        return;
    };
    let Some(first) = route.nodes.first() else {
        return;
    };
    let mut node = 0;
    let mut forward = true;
    if crate::game_loop::space::position::maybe_position(world, npc_oid)
        .is_some_and(|p| p.x == first.x && p.y == first.y)
        && let Some(next) = advance(world, route, 0, &mut forward)
    {
        node = next;
    }
    let Some(&crate::data::route_data::WalkNode { x, y, z, .. }) = route.nodes.get(node) else {
        return;
    };
    // `!npc.isInsideRadius3D(node, 3000)`.
    if !crate::game_loop::space::distance::within_3d_xyz(world, npc_oid, x, y, z, 3000.0) {
        super::relocate_npc(world, npc_oid, x, y, z, 0);
    }
    world.objects.add_components(
        &npc_oid,
        WalkState {
            route_idx,
            node,
            forward,
            travelling: true,
            resume_at: 0,
            fought: false,
        },
    );
    go_to_node(world, npc_oid, route_idx, node);
}

/// Off to a node, at the pace the route gives for it.
fn go_to_node(world: &mut World, npc_oid: i32, route_idx: usize, node: usize) {
    let Some((x, y, z, run)) = world
        .data
        .routes
        .get(route_idx)
        .and_then(|r| r.nodes.get(node))
        .map(|n| (n.x, n.y, n.z, n.run))
    else {
        return;
    };
    if run {
        super::ai::set_running(world, npc_oid);
    } else {
        super::ai::set_walking(world, npc_oid);
    }
    super::ai::move_npc_to(world, npc_oid, x, y, z);
}

/// Whether a fight keeps the NPC from its route. One without its own AI goes
/// on.
fn fights(world: &World, npc_oid: i32) -> bool {
    use crate::model::components::combat::CoreAiDisabled;
    world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack)
        && !world.objects.has_component::<CoreAiDisabled>(&npc_oid)
}

/// `Attackable.addDamage`'s walker stop: `if (isWalker() &&
/// !isCoreAIDisabled() && isOnWalk(this)) stopMoving(this, false, true)` —
/// struck on its route, the NPC is marked stopped by the fight at once, so the
/// route resumes once the fight is over rather than being taken for a walk
/// cut short.
pub(crate) fn stop_by_attack(world: &mut World, npc_oid: i32) {
    use crate::model::components::combat::CoreAiDisabled;
    if world.objects.has_component::<CoreAiDisabled>(&npc_oid) {
        return;
    }
    let Some(mut state) = world.objects.get_component::<WalkState>(&npc_oid).copied() else {
        return;
    };
    if !state.fought {
        state.fought = true;
        world.objects.add_components(&npc_oid, state);
    }
}

/// `WalkingManager.cancelMoving(npc)`.
pub(crate) fn cancel_route(world: &mut World, npc_oid: i32) {
    world.objects.remove_component::<WalkState>(&npc_oid);
}

/// One sweep over every NPC on a route.
pub(crate) fn walker_tick(world: &mut World) {
    let mut walkers: Vec<(i32, WalkState)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::npc::Npc, &WalkState)>(|(npc, w)| {
            walkers.push((npc.object_id, *w));
        });

    for (oid, mut state) in walkers {
        // `WalkingManager.onDeath` cancels the route permanently.
        if is_dead(world, oid) {
            world.objects.remove_component::<WalkState>(&oid);
            continue;
        }
        if fights(world, oid) {
            if !state.fought {
                state.fought = true;
                world.objects.add_components(&oid, state);
            }
            continue;
        }
        // Still walking this leg.
        if world.objects.has_component::<Movement>(&oid) {
            continue;
        }

        // Borrowed per use rather than cloned — Gordon's 67-node route was
        // being copied wholesale every second, mid-delay ticks included.
        if world.data.routes.get(state.route_idx).is_none() {
            world.objects.remove_component::<WalkState>(&oid);
            continue;
        }

        if state.fought {
            state.fought = false;
            world.objects.add_components(&oid, state);
            if state.travelling {
                go_to_node(world, oid, state.route_idx, state.node);
                continue;
            }
        }

        if state.travelling {
            // A walker that stopped short of its node waits for the walk
            // check task, which sends it on to the same node.
            if state.resume_at != 0 {
                if world.tick >= state.resume_at {
                    state.resume_at = 0;
                    world.objects.add_components(&oid, state);
                    go_to_node(world, oid, state.route_idx, state.node);
                }
                continue;
            }
            // `onArrived` notifies `ON_NPC_MOVE_NODE_ARRIVED` first, then
            // goes on only when the NPC is really within 10 of the node.
            let npc_id = super::npc_id_of(world, oid);
            if let Some(npc_id) = npc_id {
                crate::game_loop::quests::dispatch::notify_node_arrived(world, oid, npc_id);
            }
            let at_node = world
                .data
                .routes
                .get(state.route_idx)
                .and_then(|r| r.nodes.get(state.node))
                .map(|n| (n.x, n.y))
                .zip(crate::game_loop::space::position::maybe_position(
                    world, oid,
                ))
                .is_some_and(|((x, y), p)| {
                    f64::from(p.x - x).hypot(f64::from(p.y - y)) <= NODE_ARRIVAL_RADIUS
                });
            if !at_node {
                if world.objects.has_component::<WalkState>(&oid) {
                    state.resume_at = world.tick + crate::model::ticks::ms_to_ticks(WALK_CHECK_MS);
                    world.objects.add_components(&oid, state);
                }
                continue;
            }
            // The `Movement` vanished, so the NPC reached `node`: bank its
            // delay, then wait (Java schedules `ArrivedTask` with the node's
            // `delay` and blocks the walk check meanwhile).
            let Some(route) = world.data.routes.get(state.route_idx) else {
                continue;
            };
            let delay_ticks = route
                .nodes
                .get(state.node)
                .map_or(0, |n| n.delay.max(0) as u64 * 10)
                // `100 + delay * 1000` ms.
                + 1;
            let chat = route
                .nodes
                .get(state.node)
                .map(|n| n.chat.clone())
                .unwrap_or_default();
            // `calculateNextNode` runs on arrival. Stepping past the last node
            // fires `ON_NPC_MOVE_ROUTE_FINISHED` on every pass, repeating or
            // not; a `conveyor` route then teleports back to the spawn point.
            let wraps = route.repeat_style != RepeatStyle::Random
                && state.forward
                && state.node + 1 == route.nodes.len();
            let conveyor =
                wraps && route.repeat && route.repeat_style == RepeatStyle::TeleportFirst;
            // A route that has run out ends there, whatever its last node's
            // delay.
            let mut forward = state.forward;
            let over = advance(world, route, state.node, &mut forward).is_none();
            state.travelling = false;
            state.resume_at = world.tick + delay_ticks;
            if over {
                world.objects.remove_component::<WalkState>(&oid);
            } else {
                world.objects.add_components(&oid, state);
            }
            if conveyor
                && let Some((x, y, z)) = world
                    .objects
                    .get_component::<crate::model::npc::Npc>(&oid)
                    .map(|n| n.spawn_loc)
            {
                // `npc.teleToLocation(npc.getSpawn().getLocation())`.
                let heading = crate::game_loop::space::position::maybe_position(world, oid)
                    .map_or(0, |p| p.heading);
                super::relocate_npc(world, oid, x, y, z, heading);
            }
            // `onArrived`: the node's `string` is said aloud.
            if !chat.is_empty() {
                super::say::npc_say_text(world, oid, &chat);
            }
            if wraps && let Some(npc_id) = npc_id {
                crate::game_loop::quests::dispatch::notify_route_finished(world, oid, npc_id);
            }
            continue;
        }

        if world.tick < state.resume_at {
            continue;
        }

        // Delay served — pick the next node.
        let next = world
            .data
            .routes
            .get(state.route_idx)
            .and_then(|route| advance(world, route, state.node, &mut state.forward));
        let Some(next) = next else {
            // A non-repeating route ends at its last node.
            world.objects.remove_component::<WalkState>(&oid);
            continue;
        };
        state.node = next;
        state.travelling = true;
        state.resume_at = 0;
        world.objects.add_components(&oid, state);

        go_to_node(world, oid, state.route_idx, next);
    }
}

/// `WalkInfo.calculateNextNode`. Returns the next node index, or `None` when a
/// non-repeating route has run out.
///
/// The `GoBack` arithmetic is Java's and looks odd on purpose: on overrunning
/// the last node it steps back **two** (`_currentNode -= 2`), because the
/// index was already incremented past the end — landing on the second-to-last
/// node, which is the first step of the return leg.
fn advance(
    world: &World,
    route: &crate::data::route_data::WalkRoute,
    current: usize,
    forward: &mut bool,
) -> Option<usize> {
    let count = route.nodes.len();
    if count == 0 {
        return None;
    }

    if route.repeat_style == RepeatStyle::Random {
        if count == 1 {
            return Some(0);
        }
        let mut next = current;
        while next == current {
            next = world.draw(count as i32) as usize;
        }
        return Some(next);
    }

    let mut node = current as i64 + if *forward { 1 } else { -1 };

    if node == count as i64 {
        // Ran past the last node.
        if !route.repeat {
            return None;
        }
        match route.repeat_style {
            RepeatStyle::GoBack => {
                *forward = false;
                node -= 2;
            }
            // `conveyor` (the four `YeS_*` routes) has already been
            // teleported to its spawn point on arrival (`walker_tick`); from
            // there it walks to node 0.
            RepeatStyle::GoFirst | RepeatStyle::TeleportFirst => node = 0,
            _ => return None,
        }
    } else if node < 0 {
        // Retraced past the first node — turn around again.
        node = 1;
        *forward = true;
    }

    let node = node.clamp(0, count as i64 - 1) as usize;
    Some(node)
}
