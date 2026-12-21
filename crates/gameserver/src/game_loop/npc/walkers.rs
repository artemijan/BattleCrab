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
use commons::util::rnd;

/// The sweep runs every tick: Java's `ArrivedTask` fires 100 ms plus the
/// node's delay after the arrival, which a one-second sweep rounded up by
/// as much as a second at each node.
pub(crate) const WALKER_PERIOD: u64 = 1;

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

/// `WalkingManager.onSpawn`: attach the route a target names for this NPC
/// id at its spawn point. Called from the spawn path, next to the minion hook.
pub(crate) fn on_npc_spawn(world: &mut World, npc_oid: i32, npc_id: i32) {
    let Some(spawn_loc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .map(|n| n.spawn_loc)
    else {
        return;
    };
    let Some((route_idx, route)) = world.data.routes.route_for_spawn(npc_id, spawn_loc) else {
        return;
    };
    if route.nodes.is_empty() {
        return;
    }
    world.objects.add_components(
        &npc_oid,
        WalkState {
            route_idx,
            node: 0,
            forward: true,
            travelling: false,
            resume_at: 0,
            fought: false,
        },
    );
}

/// `WalkingManager.startMoving(npc, routeName)`: off to the route's first
/// node, then along it.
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
    let Some(first) = world.data.routes.routes[route_idx].nodes.first() else {
        return;
    };
    let (x, y, z) = (first.x, first.y, first.z);
    // `!npc.isInsideRadius3D(node, 3000)`.
    if !crate::geo::distance::within_3d_xyz(world, npc_oid, x, y, z, 3000.0) {
        super::relocate_npc(world, npc_oid, x, y, z, 0);
    }
    world.objects.add_components(
        &npc_oid,
        WalkState {
            route_idx,
            node: 0,
            forward: true,
            travelling: true,
            resume_at: 0,
            fought: false,
        },
    );
    go_to_node(world, npc_oid, route_idx, 0);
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
            // The `Movement` vanished, so the NPC reached `node`: bank its
            // delay, then wait (Java schedules `ArrivedTask` with the node's
            // `delay` and blocks the walk check meanwhile).
            let delay_ticks = world
                .data
                .routes
                .get(state.route_idx)
                .and_then(|r| r.nodes.get(state.node))
                .map_or(0, |n| n.delay.max(0) as u64 * 10)
                // `100 + delay * 1000` ms.
                + 1;
            if let Some(npc_id) = super::npc_id_of(world, oid) {
                crate::game_loop::quests::dispatch::notify_node_arrived(world, oid, npc_id);
            }
            state.travelling = false;
            state.resume_at = world.tick + delay_ticks;
            // `calculateNextNode` runs on arrival: a route that has run out
            // ends there, whatever its last node's delay.
            let mut forward = state.forward;
            let over = world
                .data
                .routes
                .get(state.route_idx)
                .is_some_and(|r| advance(r, state.node, &mut forward).is_none());
            if !over {
                world.objects.add_components(&oid, state);
                continue;
            }
            state.resume_at = world.tick;
        }

        if world.tick < state.resume_at {
            continue;
        }

        // Delay served — pick the next node.
        let next = world
            .data
            .routes
            .get(state.route_idx)
            .and_then(|route| advance(route, state.node, &mut state.forward));
        let Some(next) = next else {
            // A non-repeating route ends at its last node.
            world.objects.remove_component::<WalkState>(&oid);
            if let Some(npc_id) = super::npc_id_of(world, oid) {
                crate::game_loop::quests::dispatch::notify_route_finished(world, oid, npc_id);
            }
            continue;
        };
        state.node = next;
        state.travelling = true;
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
            next = rnd::get(count as i32) as usize;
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
            // `conveyor` teleports rather than walks back; without NPC
            // teleport plumbing it behaves as `cycle` here.
            // `TeleportFirst` would teleport rather than walk back to node 0.
            // Not a deferral: no route in `dist/game/data` declares that repeat
            // style, so the branch has no way to be reached.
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
