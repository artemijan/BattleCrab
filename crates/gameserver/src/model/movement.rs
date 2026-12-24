//! Port of `Creature.MoveData`/`Creature.updatePosition`: each tick a mover
//! covers its speed's share of the distance left to its destination (minus
//! a collision radius, as Java does), plus multi-segment route following when the move carries a geodata
//! path (`geoPath`/`onGeodataPathIndex`/`moveToNextRoutePoint`). Java's
//! `disregardingGeodata` flag has no equivalent — the conditions it tracks
//! (inactive region, flying, water, vehicles) don't exist yet.

/// The geodata route attached to a pathfound move — Java `MoveData.geoPath` +
/// `onGeodataPathIndex`/`geoPathAccurateTx`/`geoPathAccurateTy`/`geoPathGtx`/
/// `geoPathGty` flattened into one struct (present ⇔ the Java index != -1).
#[derive(Debug, Clone, PartialEq)]
pub struct GeoPath {
    /// Route points in world coordinates (`CellPathFinding.findPath` output).
    pub points: Vec<(i32, i32, i32)>,
    /// Index of the point the current segment is heading to.
    pub index: usize,
    /// The player-requested destination — the final segment aims here rather
    /// than at the last cell-centre route point.
    pub accurate_tx: i32,
    pub accurate_ty: i32,
    /// Geo cell of the requested destination, for the "re-click on the cell
    /// we are already pathing to" ignore check.
    pub gtx: i32,
    pub gty: i32,
}

impl GeoPath {
    /// Java `isOnGeodataPath()`: false once the final route point is the
    /// active segment — arrival there ends the move.
    pub fn has_next(&self) -> bool {
        self.index != self.points.len() - 1
    }
}

/// Java `Creature.MoveData`. `Some` on the `Movement` component ⇔ the
/// creature is currently moving (mirrors Java's nullable `_move`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MoveData {
    pub start_x: i32,
    pub start_y: i32,
    pub start_z: i32,
    pub dest_x: i32,
    pub dest_y: i32,
    pub dest_z: i32,
    /// `world.tick` when the move began (`moveStartTime`).
    pub start_tick: u64,
    /// Java's `ticksToMove`: ticks (100 ms each, `TICKS_PER_SECOND` = 10)
    /// the leg would take at the speed it started with. Only the
    /// "longer than 3 s" check reads it; arrival is [`tick`]'s own
    /// per-tick fraction of what is left.
    pub total_ticks: u64,
    /// The speed of the last update. [`tick`] reads the mover's live speed
    /// (`getMoveSpeed()`, as Java does every tick); this is the fallback for
    /// a mover without `Speeds`.
    pub speed: f64,
    /// The remaining pathfound route, `None` for plain straight moves.
    pub geo_path: Option<GeoPath>,
    /// `moveTimestamp`, `xAccurate`, `yAccurate`: the tick of the last update
    /// and the unrounded position it left. `None` until the first update,
    /// which starts from `start_tick` and the mover's position, as Java's
    /// `moveTimestamp == 0` branch does.
    pub progress: Option<(u64, f64, f64)>,
    /// `MoveData.lastBroadcastTime`: the tick `broadcastMoveToLocation` last
    /// announced this move, `None` before any (Java's 0). A move that starts
    /// on `MoveToLocation` (`moveTo`, a routed move) or a route point sets it;
    /// a direct chase's `MoveToPawn` does not, so its first update resends at
    /// once. A mid-leg speed change keeps it.
    pub last_broadcast_tick: Option<u64>,
}

/// Port of `Util.calculateHeadingFrom(double dx, double dy)`.
pub fn calculate_heading(dx: f64, dy: f64) -> i32 {
    let mut angle_target = dy.atan2(dx).to_degrees();
    if angle_target < 0.0 {
        angle_target += 360.0;
    }
    (angle_target * 182.044444444) as i32
}

/// Port of `enums/Position` — where the attacker stands relative to the
/// target's facing (drives positional crit/hit bonuses and the proximity
/// damage bonus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Position {
    Front,
    Side,
    Back,
}

/// `Position.getPosition(from, to)`: compare the target's heading with the
/// from→to direction. `diff` near 0 (same facing, attacker behind) = BACK,
/// near 0x8000 (facing each other) = FRONT, the quarter-turn bands = SIDE.
pub fn get_position(from_x: i32, from_y: i32, to_x: i32, to_y: i32, to_heading: i32) -> Position {
    let heading_to = calculate_heading((to_x - from_x) as f64, (to_y - from_y) as f64);
    let diff = (to_heading - heading_to).abs();
    if (0x2000..=0x6000).contains(&diff) || ((diff - 0xA000) as u32 as u64) <= 0x4000 {
        Position::Side
    } else if ((diff - 0x2000) as u32 as u64) <= 0xC000 {
        Position::Front
    } else {
        Position::Back
    }
}

/// What a mover's step needs from outside its own components: the collision
/// radius `updatePosition` takes off the distance left, and whether it is
/// floating (flying, or in water outside a castle).
#[derive(Clone, Copy)]
struct StepContext {
    collision: f64,
    floating: bool,
}

/// `updatePosition`'s collision term: the target's radius when the mover's AI
/// is attacking a creature, its own otherwise. NPCs and summons hold no
/// `_target`; the creature their chase runs at (`pawn_target`) stands in for it.
fn step_context(world: &crate::world::World, id: i32) -> StepContext {
    use crate::model::components::space::Collision;
    let radius = |oid: i32| -> f64 {
        if let Some(door) = world
            .objects
            .get_component::<crate::model::door::Door>(&oid)
        {
            return crate::game_loop::combat::door_collision_radius(world, door.door_id);
        }
        world
            .objects
            .get_component::<Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    use crate::model::components::combat::{Intent, TargetRef};
    let attack_target = if world.objects.has_component::<crate::model::Player>(&id) {
        let attacking = matches!(
            world.objects.get_component::<Intent>(&id),
            Some(Intent(crate::model::PlayerIntent::Attack { .. }))
        );
        match world.objects.get_component::<TargetRef>(&id) {
            Some(TargetRef(target)) if attacking => *target,
            _ => None,
        }
    } else {
        world
            .objects
            .get_component::<crate::model::npc::NpcAi>(&id)
            .filter(|ai| {
                ai.intention == crate::model::npc::NpcIntention::Attack && ai.pawn_target != 0
            })
            .map(|ai| ai.pawn_target)
    };
    let collision = match attack_target {
        Some(t) if t != id && world.objects.contains_id(&t) => radius(t),
        _ => radius(id),
    };
    let flying = world
        .objects
        .get_component::<crate::model::Player>(&id)
        .is_some_and(crate::model::Player::is_flying)
        || crate::game_loop::npc::npc_template(world, id).is_some_and(|t| t.flying);
    StepContext {
        collision,
        floating: flying || crate::game_loop::space::position::is_in_water(world, id),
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
pub fn tick(world: &mut crate::world::World) -> TickOutcome {
    use crate::model::components::space::{Movement, Position};
    use crate::model::components::stats::Speeds;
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
        Option<&crate::model::Player>,
        Option<&crate::model::npc::Npc>,
    )>(|(_, player, npc)| {
        if let Some(id) = player.map(|p| p.object_id).or(npc.map(|n| n.object_id)) {
            mover_ids.push(id);
        }
    });
    let contexts: std::collections::HashMap<i32, StepContext> = mover_ids
        .into_iter()
        .map(|id| (id, step_context(world, id)))
        .collect();
    world.objects.for_each_mut::<(
        &mut Movement,
        &mut Position,
        Option<&Speeds>,
        Option<&crate::model::Player>,
        Option<&crate::model::npc::Npc>,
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
        .partition(|&id| crate::game_loop::abnormal::is_movement_disabled(world, id));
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
fn layer_jump_guard(world: &mut crate::world::World, jumps: Vec<(i32, (i32, i32, i32))>) {
    use crate::model::components::space::{Movement, Position};
    for (id, (px, py, pz)) in jumps {
        let Some(t) = crate::game_loop::npc::npc_template(world, id) else {
            continue;
        };
        if !t.is_attackable_class()
            || t.flying
            || crate::game_loop::space::position::is_in_water(world, id)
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
            .get_component::<crate::model::npc::Npc>(&id)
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

/// `Creature.moveToNextRoutePoint`, minus the packet send (the caller's job):
/// rewrite `m` in place for the next segment of its geodata path. Returns
/// false — final arrival — when there is no next route point or the mover
/// can no longer move (speed ≤ 0).
fn advance_route(
    m: &mut MoveData,
    pos: &mut crate::model::components::space::Position,
    speed: f64,
    now: u64,
) -> bool {
    let Some(path) = &mut m.geo_path else {
        return false;
    };
    if !path.has_next() || speed <= 0.0 {
        return false;
    }
    path.index += 1;
    // The last segment heads to the accurate (requested) destination, not
    // the cell-centre route point.
    let (dest_x, dest_y, dest_z) = if path.index == path.points.len() - 1 {
        (
            path.accurate_tx,
            path.accurate_ty,
            path.points[path.index].2,
        )
    } else {
        path.points[path.index]
    };
    m.start_x = pos.x;
    m.start_y = pos.y;
    m.start_z = pos.z;
    m.dest_x = dest_x;
    m.dest_y = dest_y;
    m.dest_z = dest_z;
    m.start_tick = now;
    // A fresh `MoveData`: its first update starts from here.
    m.progress = None;
    // `moveToNextRoutePoint`'s `broadcastMoveToLocation(true)`.
    m.last_broadcast_tick = Some(now);
    let dx = (dest_x - pos.x) as f64;
    let dy = (dest_y - pos.y) as f64;
    let distance = (dx * dx + dy * dy).sqrt();
    m.total_ticks = (10.0 * distance / speed) as u64;
    m.speed = speed;
    if distance != 0.0 {
        pos.heading = calculate_heading(dx, dy);
    }
    true
}
