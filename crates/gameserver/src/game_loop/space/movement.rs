use crate::game_loop::space::distance::collision_radius;
use commons::number::ToNumber;
use data::model::movement::{MoveData, advance_route};

#[derive(Clone, Copy)]
struct StepContext {
    collision: f64,
    floating: bool,
}

/// The radius is the target's when the mover is attacking a creature, its own
/// otherwise. A plain `moveTo` keeps the AI's target.
fn step_context(world: &crate::game_loop::world::World, id: i32) -> StepContext {
    use data::model::components::combat::{Intent, TargetRef};
    let radius = |oid: i32| -> f64 {
        if let Some(door) = world.objects.get_component::<data::model::door::Door>(&oid) {
            return crate::game_loop::combat::door_collision_radius(world, door.door_id);
        }
        collision_radius(world, oid)
    };
    let attack_target = if world.objects.has_component::<data::model::Player>(&id) {
        let attacking = matches!(
            world.objects.get_component::<Intent>(&id),
            Some(Intent(data::model::PlayerIntent::Attack { .. }))
        );
        match world.objects.get_component::<TargetRef>(&id) {
            Some(TargetRef(target)) if attacking => *target,
            _ => None,
        }
    } else {
        world
            .objects
            .get_component::<data::model::npc::NpcAi>(&id)
            .filter(|ai| ai.intention == data::model::npc::NpcIntention::Attack && ai.target != 0)
            .map(|ai| ai.target)
    };
    let collision = match attack_target {
        Some(t) if t != id && world.objects.contains_id(&t) => radius(t),
        _ => radius(id),
    };
    let flying = world
        .objects
        .get_component::<data::model::Player>(&id)
        .is_some_and(data::model::Player::is_flying)
        || crate::game_loop::npc::npc_template(world, id).is_some_and(|t| t.flying);
    StepContext {
        collision,
        floating: flying || crate::game_loop::space::position::move_to::is_in_water(world, id),
    }
}

/// Moves the fraction `passed / (distance left - collision)`, so it speeds up
/// near the end and arrives a collision radius early. `None` when this tick was
/// already computed.
fn step(
    m: &mut MoveData,
    cur: (i32, i32, i32),
    speed: f64,
    now: u64,
    ctx: StepContext,
) -> Option<((i32, i32, i32), bool)> {
    let (last, mut x_acc, mut y_acc) =
        m.progress
            .unwrap_or((m.start_tick, f64::from(cur.0), f64::from(cur.1)));
    if last == now {
        m.progress = Some((last, x_acc, y_acc));
        return None;
    }
    let dx = f64::from(m.dest_x) - x_acc;
    let dy = f64::from(m.dest_y) - y_acc;
    let dz = f64::from(m.dest_z - cur.2);
    let mut delta = dx * dx + dy * dy;
    // A tolerance for client and server geodata disagreeing about z.
    if !ctx.floating && delta < 10000.0 && dz * dz > 2500.0 {
        delta = delta.sqrt();
    } else {
        delta = (delta + dz * dz).sqrt();
    }
    delta = (delta - ctx.collision).max(0.00001);
    let mut dist_fraction = f64::MAX;
    if delta > 1.0 {
        let dist_passed = speed * now.saturating_sub(last).to_f64() / 10.0;
        dist_fraction = dist_passed / delta;
    }
    m.speed = speed;
    if dist_fraction > 1.0 {
        m.progress = Some((now, f64::from(m.dest_x), f64::from(m.dest_y)));
        return Some(((m.dest_x, m.dest_y, m.dest_z), true));
    }
    let new_z = cur.2 + (dz * dist_fraction + 0.5).to_i32();
    x_acc += dx * dist_fraction;
    y_acc += dy * dist_fraction;
    m.progress = Some((now, x_acc, y_acc));
    Some(((x_acc.to_i32(), y_acc.to_i32(), new_z), false))
}

#[derive(Debug, Default)]
pub struct TickOutcome {
    pub moved_npcs: Vec<i32>,
    /// Only these players have their region and zones revalidated, so every
    /// other writer of `Position` must call `update_region` / `revalidate_zone`
    /// itself.
    pub moved_players: Vec<i32>,
    pub route_advanced: Vec<i32>,
    pub arrived: Vec<i32>,
    /// The subset of `arrived` that stopped because it can no longer move: it
    /// gets no arrival `MoveToLocation`.
    pub route_stopped: Vec<i32>,
}

pub fn tick(world: &mut crate::game_loop::world::World) -> TickOutcome {
    use data::model::components::space::{Movement, Position};
    use data::model::components::stats::Speeds;
    let now = world.tick;
    let mut out = TickOutcome::default();
    let mut arrived: Vec<i32> = Vec::new();
    let mut layer_jumps: Vec<(i32, (i32, i32, i32))> = Vec::new();
    let mut mover_ids: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &Movement,
        Option<&data::model::Player>,
        Option<&data::model::npc::Npc>,
    )>(|(_, player, npc)| {
        if let Some(id) = player.map(|p| p.object_id).or(npc.map(|n| n.object_id)) {
            mover_ids.push(id);
        }
    });
    let contexts: rustc_hash::FxHashMap<i32, StepContext> = mover_ids
        .into_iter()
        .map(|id| (id, step_context(world, id)))
        .collect();
    world.objects.for_each_mut::<(
        &mut Movement,
        &mut Position,
        Option<&Speeds>,
        Option<&data::model::Player>,
        Option<&data::model::npc::Npc>,
    )>(|(mut m, mut pos, speeds, player, npc)| {
        let object_id = player.map(|p| p.object_id).or(npc.map(|n| n.object_id));
        let Some(ctx) = object_id.and_then(|id| contexts.get(&id).copied()) else {
            return;
        };
        let speed = speeds.map_or(m.0.speed, Speeds::move_speed);
        let Some(((x, y, z), done)) = step(&mut m.0, (pos.x, pos.y, pos.z), speed, now, ctx) else {
            return;
        };
        if let Some(npc) = npc
            && !done
            && !ctx.floating
            && (z - pos.z).abs() > 300
        {
            layer_jumps.push((npc.object_id, (pos.x, pos.y, pos.z)));
        }
        pos.x = x;
        pos.y = y;
        pos.z = z;
        if let Some(npc) = npc {
            out.moved_npcs.push(npc.object_id);
        }
        if let Some(player) = player {
            out.moved_players.push(player.object_id);
        }
        if done && let Some(id) = object_id {
            if advance_route(&mut m.0, &mut pos, speed, now) {
                out.route_advanced.push(id);
            } else {
                arrived.push(id);
            }
        }
    });
    let (stopped, advanced): (Vec<i32>, Vec<i32>) = std::mem::take(&mut out.route_advanced)
        .into_iter()
        .partition(|&id| crate::game_loop::skills::abnormal::is_movement_disabled(world, id));
    out.route_advanced = advanced;
    arrived.extend(stopped.iter().copied());
    out.route_stopped = stopped;
    for &id in &arrived {
        world.objects.remove_component::<Movement>(&id);
    }
    out.arrived = arrived;
    layer_jump_guard(world, layer_jumps);
    out
}

/// An attackable not flying or in water does not take a step that changes z by
/// more than 300: with a spawn it is teleported onto it, without one it stops.
fn layer_jump_guard(
    world: &mut crate::game_loop::world::World,
    jumps: Vec<(i32, (i32, i32, i32))>,
) {
    use data::model::components::space::{Movement, Position};
    for (id, (px, py, pz)) in jumps {
        let Some(t) = crate::game_loop::npc::npc_template(world, id) else {
            continue;
        };
        if !t.is_attackable_class()
            || t.flying
            || crate::game_loop::space::position::move_to::is_in_water(world, id)
        {
            continue;
        }
        if world
            .objects
            .has_component::<crate::game_loop::npc::minions::MinionOf>(&id)
        {
            world.objects.remove_component::<Movement>(&id);
            if let Some(pos) = world.objects.get_component_mut::<Position>(&id) {
                pos.x = px;
                pos.y = py;
                pos.z = pz;
            }
            continue;
        }
        let Some(spawn) = world
            .objects
            .get_component::<data::model::npc::Npc>(&id)
            .map(|n| n.spawn_loc)
        else {
            continue;
        };
        // Heading 0 keeps the current one.
        crate::game_loop::npc::relocate_npc(world, id, spawn.0, spawn.1, spawn.2, 0);
    }
}
