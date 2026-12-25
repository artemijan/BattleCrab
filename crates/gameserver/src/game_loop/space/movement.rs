//! The per-tick mover sweep — Java `Creature.updatePosition` run for every
//! moving creature, the world-reading half of [`data::model::movement`]: the
//! step context (the attack target's collision radius, flying, water), the
//! sweep itself, and the Attackable layer-jump guard.

use data::model::movement::{MoveData, advance_route};

/// What a mover's step needs from outside its own components: the collision
/// radius `updatePosition` takes off the distance left, and whether it is
/// floating (flying, or in water outside a castle).
#[derive(Clone, Copy)]
struct StepContext {
    collision: f64,
    floating: bool,
}

/// `updatePosition`'s collision term: the target's radius when the mover's AI
/// is attacking a creature, its own otherwise. An NPC's or summon's target is
/// its AI's (`NpcAi.target`), which a plain `moveTo` keeps.
fn step_context(world: &crate::game_loop::world::World, id: i32) -> StepContext {
    use data::model::components::space::Collision;
    let radius = |oid: i32| -> f64 {
        if let Some(door) = world.objects.get_component::<data::model::door::Door>(&oid) {
            return crate::game_loop::combat::door_collision_radius(world, door.door_id);
        }
        world
            .objects
            .get_component::<Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    use data::model::components::combat::{Intent, TargetRef};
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

/// One `updatePosition` step: from the last update to `now`, move the
/// fraction `distPassed / (distance left − collision)` of what is left
/// (Java's arrival timing: faster than the speed near the end, and an
/// arrival a collision radius early). Returns the new position and whether
/// the mover arrived (`distFraction > 1`, placed on the destination), or
/// `None` when this tick was already computed (`moveTimestamp == gameTicks`).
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
    // "Z coordinate will follow client values": from the current z.
    let dz = f64::from(m.dest_z - cur.2);
    let mut delta = dx * dx + dy * dy;
    // "Close enough, allows error between client and server geodata".
    if !ctx.floating && delta < 10000.0 && dz * dz > 2500.0 {
        delta = delta.sqrt();
    } else {
        delta = (delta + dz * dz).sqrt();
    }
    delta = (delta - ctx.collision).max(0.00001);
    let mut dist_fraction = f64::MAX;
    if delta > 1.0 {
        let dist_passed = speed * now.saturating_sub(last) as f64 / 10.0;
        dist_fraction = dist_passed / delta;
    }
    m.speed = speed;
    if dist_fraction > 1.0 {
        m.progress = Some((now, f64::from(m.dest_x), f64::from(m.dest_y)));
        return Some(((m.dest_x, m.dest_y, m.dest_z), true));
    }
    let new_z = cur.2 + (dz * dist_fraction + 0.5) as i32;
    x_acc += dx * dist_fraction;
    y_acc += dy * dist_fraction;
    m.progress = Some((now, x_acc, y_acc));
    // `(int) move.xAccurate`: truncated toward zero.
    Some(((x_acc as i32, y_acc as i32, new_z), false))
}

/// What `tick` observed, so the caller can fire the follow-up packets/events.
#[derive(Debug, Default)]
pub struct TickOutcome {
    /// NPCs whose position changed (region re-index/visibility deltas).
    pub moved_npcs: Vec<i32>,
    /// Players whose position changed — the only players whose region/zone
    /// membership can have moved with it, so `visibility::movement_tick`
    /// revalidates exactly these instead of sweeping everyone online. Every
    /// *other* Position writer (teleports, respawn, slides) already calls
    /// `update_region`/`revalidate_zone` itself; the debug region-index check
    /// keeps that contract honest.
    pub moved_players: Vec<i32>,
    /// Movers that finished a route segment and started the next one — the
    /// caller broadcasts `MoveToLocation` for the new segment (Java
    /// `moveToNextRoutePoint` → `broadcastMoveToLocation`).
    pub route_advanced: Vec<i32>,
    /// Movers that reached their destination this tick — Java's
    /// `CreatureAI.onEvtArrived`: the `AI_INTENTION_MOVE_TO` → `ACTIVE` reset,
    /// the think and `ON_NPC_MOVE_FINISHED` (see `visibility::movement_tick`).
    pub arrived: Vec<i32>,
    /// The subset of `arrived` that stopped at a route point because it can
    /// no longer move — still on its geodata path when it stopped, so it gets
    /// no arrival `MoveToLocation`.
    pub route_stopped: Vec<i32>,
}

/// `Creature.updatePosition`: advance **every** mover — player or NPC — one
/// tick in a single presence-filtered sweep (only entities carrying
/// `Movement` are visited; arrivals are collected and their component
/// removed after the iteration). Called unconditionally every game-loop
/// iteration (100 ms), not gated like the slower fixed-rate systems —
/// movement must keep the server's authoritative position current.
/// A mover that finishes a segment of a geodata path advances to the next
/// route point instead of arriving (`Creature.moveToNextRoutePoint`: new
/// destination, ticks recomputed at the current speed, heading updated); the
/// final segment aims at the accurate requested destination. The packets that
/// follow (route segments, the arrival `MoveToLocation`, an attackable's
/// once-a-second chase resend) are the caller's.
pub fn tick(world: &mut crate::game_loop::world::World) -> TickOutcome {
    use data::model::components::space::{Movement, Position};
    use data::model::components::stats::Speeds;
    let now = world.tick;
    let mut out = TickOutcome::default();
    let mut arrived: Vec<i32> = Vec::new();
    // NPCs whose step this tick changed z by more than 300, with where they
    // stood before it (the Attackable layer-jump guard below).
    let mut layer_jumps: Vec<(i32, (i32, i32, i32))> = Vec::new();
    // The per-mover context reads other objects (the attack target's radius,
    // zones), which the sweep below cannot; gather it first.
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
    // `moveToNextRoutePoint`: `if (speed <= 0 || isMovementDisabled())` the
    // move is cancelled and the mover has arrived at the route point (round
    // 23: a rooted or stunned mover walked on along its path). Checked after
    // the sweep, which cannot read the effect flags.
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

/// `updatePosition`: "Prevent attackables teleporting to another ground
/// layer while moving" — an `Attackable` that is neither flying nor in water
/// and whose partial step would change its z by more than 300 does not take
/// the step: one with a spawn is teleported onto it, its lists cleared and
/// its AI idle; a spawnless one (a minion) just stops where it stood.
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
        let heading = world
            .objects
            .get_component::<Position>(&id)
            .map_or(0, |p| p.heading);
        // `relocate_npc` stops the move, clears the aggro list (the attack-by
        // list is the same structure here) and drops the AI to rest.
        crate::game_loop::npc::relocate_npc(world, id, spawn.0, spawn.1, spawn.2, heading);
    }
}
