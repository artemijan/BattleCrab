use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests::dispatch::{Arrival, notify_arrival};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Movement;
use data::model::npc::{NpcAi, NpcIntention};
use data::route_data::RepeatStyle;

/// Runs every tick: a one-second sweep would add up to a second at each node.
pub(crate) const WALKER_PERIOD: u64 = 1;

const WALK_CHECK_MS: u64 = 10_000;

const NODE_ARRIVAL_RADIUS: f64 = 10.0;

pub(crate) fn handle_walker_start(world: &mut World, npc_oid: i32, route_idx: usize) {
    if world
        .objects
        .has_component::<data::model::npc::Npc>(&npc_oid)
        && !world.objects.has_component::<WalkState>(&npc_oid)
    {
        begin(world, npc_oid, route_idx);
    }
}

#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct WalkState {
    pub route_idx: usize,
    pub node: usize,
    pub forward: bool,
    pub travelling: bool,
    pub resume_at: u64,
    pub fought: bool,
}

pub(crate) fn on_npc_spawn(world: &mut World, npc_oid: i32, template_id: i32) {
    let Some(spawn_loc) = crate::game_loop::npc::spawn_loc_of(world, npc_oid) else {
        return;
    };
    let Some((route_idx, _)) = world.data.routes.route_for_spawn(template_id, spawn_loc) else {
        return;
    };
    begin(world, npc_oid, route_idx);
}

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
        if state.travelling {
            go_to_node(world, npc_oid, state.route_idx, state.node);
        }
        return;
    }
    begin(world, npc_oid, route_idx);
}

/// An NPC already on the first node heads for the second; one more than 3000
/// away is teleported there.
fn begin(world: &mut World, npc_oid: i32, route_idx: usize) {
    if is_dead(world, npc_oid) {
        return;
    }
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention != NpcIntention::Active)
    {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(WALK_CHECK_MS),
            crate::game_loop::scheduler::ScheduledTask::WalkerStart { npc_oid, route_idx },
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
    let Some(&data::route_data::WalkNode { x, y, z, .. }) = route.nodes.get(node) else {
        return;
    };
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

fn fights(world: &World, npc_oid: i32) -> bool {
    use data::model::components::combat::CoreAiDisabled;
    world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack)
        && !world.objects.has_component::<CoreAiDisabled>(&npc_oid)
}

/// Marked at once, so the route resumes after the fight instead of counting as
/// a walk cut short.
pub(crate) fn stop_by_attack(world: &mut World, npc_oid: i32) {
    use data::model::components::combat::CoreAiDisabled;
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

pub(crate) fn cancel_route(world: &mut World, npc_oid: i32) {
    world.objects.remove_component::<WalkState>(&npc_oid);
}

pub(crate) fn walker_tick(world: &mut World) {
    let mut walkers: Vec<(i32, WalkState)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::npc::Npc, &WalkState)>(|(npc, w)| {
            walkers.push((npc.object_id, *w));
        });

    for (oid, mut state) in walkers {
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
        if world.objects.has_component::<Movement>(&oid) {
            continue;
        }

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
            if state.resume_at != 0 {
                if world.tick >= state.resume_at {
                    state.resume_at = 0;
                    world.objects.add_components(&oid, state);
                    go_to_node(world, oid, state.route_idx, state.node);
                }
                continue;
            }
            let npc_id = super::npc_id_of(world, oid);
            if let Some(npc_id) = npc_id {
                notify_arrival(world, oid, npc_id, Arrival::RouteNode);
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
                    state.resume_at = world.tick + data::model::ticks::ms_to_ticks(WALK_CHECK_MS);
                    world.objects.add_components(&oid, state);
                }
                continue;
            }
            let Some(route) = world.data.routes.get(state.route_idx) else {
                continue;
            };
            let delay_ticks = route
                .nodes
                .get(state.node)
                .map_or(0, |n| n.delay.to_u64() * 10)
                + 1;
            let chat = route
                .nodes
                .get(state.node)
                .map_or_default(|n| n.chat.clone());
            let wraps = route.repeat_style != RepeatStyle::Random
                && state.forward
                && state.node + 1 == route.nodes.len();
            let conveyor =
                wraps && route.repeat && route.repeat_style == RepeatStyle::TeleportFirst;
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
                    .get_component::<data::model::npc::Npc>(&oid)
                    .map(|n| n.spawn_loc)
            {
                let heading = crate::game_loop::space::position::maybe_position(world, oid)
                    .map_or(0, |p| p.heading);
                super::relocate_npc(world, oid, x, y, z, heading);
            }
            if !chat.is_empty() {
                super::say::npc_say_text(world, oid, &chat);
            }
            if wraps && let Some(npc_id) = npc_id {
                notify_arrival(world, oid, npc_id, Arrival::Route);
            }
            continue;
        }

        if world.tick < state.resume_at {
            continue;
        }

        let next = world
            .data
            .routes
            .get(state.route_idx)
            .and_then(|route| advance(world, route, state.node, &mut state.forward));
        let Some(next) = next else {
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

/// On overrunning the last node `GoBack` steps back two, as the index was
/// already incremented past the end.
fn advance(
    world: &World,
    route: &data::route_data::WalkRoute,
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
            next = world.draw(count.to_i32()).to_usize();
        }
        return Some(next);
    }

    let mut node = current.to_i64() + if *forward { 1 } else { -1 };

    if node == count.to_i64() {
        if !route.repeat {
            return None;
        }
        match route.repeat_style {
            RepeatStyle::GoBack => {
                *forward = false;
                node -= 2;
            }
            // `conveyor` routes were already teleported to their spawn point on
            // arrival.
            RepeatStyle::GoFirst | RepeatStyle::TeleportFirst => node = 0,
            _ => return None,
        }
    } else if node < 0 {
        node = 1;
        *forward = true;
    }

    let node = node.clamp(0, count.to_i64() - 1).to_usize();
    Some(node)
}
