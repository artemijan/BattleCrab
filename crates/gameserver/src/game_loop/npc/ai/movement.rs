//! NPC movement: the leash walk home and the chase/geo-move walk paths
//! shared by every think.

use super::clear_aggro;
use super::stop_npc;
use crate::game_loop::combat;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::minions;
use crate::game_loop::npc::walkers::WalkState;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;
use data::model::components::space::Movement;
use data::model::components::space::Position;
use data::model::components::stats::Speeds;
use data::model::components::stats::Vitals;
use data::model::movement::MoveData;
use data::model::npc::NpcAi;
use network::server_packets;
/// `AttackableAI.thinkAttack`'s `AggroDistanceCheck` leash body: if `npc_oid` is
/// a leashable monster now beyond its configured range from spawn, forget every
/// target, heal to full when `AggroDistanceCheckRestoreLife` is set, and send it
/// — plus its whole escort — back to the spawn point with
/// `setIntention(MOVE_TO, spawn)`. Returns whether the leash fired (the caller
/// then ends the think).
///
/// The walk home is Java's: the mob keeps its gait (the leash does not
/// `setWalking`), the `MOVE_TO` intention keeps the 1 s think from scanning or
/// chasing on the way, a hit on the way re-aggroes it (`onActionAttacked`
/// sets ATTACK), and the arrival sets ACTIVE and thinks (`onEvtArrived`).
/// HP/MP are restored once, when the leash fires.
pub(super) fn npc_leash_return_home(world: &mut World, npc_oid: i32) -> bool {
    let Some(spawn) = leash_home_point(world, npc_oid) else {
        return false;
    };
    leash_send_home(world, npc_oid, spawn);
    // "Minions should return as well" — Java walks the leader's escort back to
    // the *leader's* spawn point, not each minion's own.
    for minion_oid in minions::live_pack(world, npc_oid) {
        leash_send_home(world, minion_oid, spawn);
    }
    true
}

/// The leash gate: `Some(spawn point)` when this NPC is over its leash radius
/// and every exemption in Java's condition lets it through. Guards/defenders
/// (not `isMonster`), route walkers (`isWalker`) and grand bosses are exempt;
/// raids only leash under `AggroDistanceCheckRaids`, instanced monsters only
/// under `AggroDistanceCheckInstances`.
fn leash_home_point(world: &World, npc_oid: i32) -> Option<(i32, i32, i32)> {
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)?;
    let spawn = npc.spawn_loc;
    let chase_range = npc.chase_range;
    let t = npc.template(&world.data)?;
    if !t.is_monster() || t.type_name == "GrandBoss" {
        return None;
    }
    let is_raid = t.is_raid();
    // `!npc.isWalker()` — a route NPC's "home" is wherever its route has it.
    // `spawn != null` — a minion has none (`MinionList.initializeNpc`); it
    // comes home with its leader's leash.
    if world.objects.has_component::<WalkState>(&npc_oid)
        || world.objects.has_component::<minions::MinionOf>(&npc_oid)
    {
        return None;
    }
    if is_raid && !world.cfg.npc.aggro_distance_check_raids {
        return None;
    }
    if instance_of(world, npc_oid) != 0 && !world.cfg.npc.aggro_distance_check_instances {
        return None;
    }
    // `spawn.getChaseRange() > 0 ? max(MAX_DRIFT_RANGE, chaseRange) : …`
    let range = f64::from(if chase_range > 0 {
        chase_range.max(world.cfg.npc.max_drift_range)
    } else if is_raid {
        world.cfg.npc.aggro_distance_check_raid_range
    } else {
        world.cfg.npc.aggro_distance_check_range
    });
    let pos = world.objects.get_component::<Position>(&npc_oid)?;
    let dist_sq = f64::from(spawn.0 - pos.x).powi(2) + f64::from(spawn.1 - pos.y).powi(2);
    (dist_sq > range * range).then_some(spawn)
}

/// One leashed mob's trip home: full HP/MP (when configured),
/// `abortAttack`, an emptied aggro list — the port's stand-in for Java's
/// `clearAggroList()` *and* `getAttackByList().clear()`, which share one
/// structure here — and `setIntention(MOVE_TO, spawn)`.
fn leash_send_home(world: &mut World, npc_oid: i32, spawn: (i32, i32, i32)) {
    if world.cfg.npc.aggro_distance_check_restore_life
        && let Some(v) = world.objects.get_component_mut::<Vitals>(&npc_oid)
    {
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    combat::abort_attack(world, npc_oid);
    clear_aggro(world, npc_oid);
    super::set_move_to_intention(world, npc_oid, spawn.0, spawn.1, spawn.2);
}

/// `moveToPawn` for a chasing NPC: walk to the edge of attack reach,
/// re-pathed every think (1 s). Java funnels this through the very same
/// `Creature.moveToLocation` geodata block as any other walk — the chase
/// destination is clamped to the last walkable cell and re-routed through the
/// path worker when the straight line is cut — and `AbstractAI.moveToPawn`
/// then broadcasts `MoveToPawn` only when the move is *not* on a geodata
/// route (a routed move announces ordinary `MoveToLocation` segments).
/// Skipping this block was how an aggroed mob glided vertically through
/// tower floors to a target on another level.
pub(crate) fn chase(world: &mut World, npc_oid: i32, target_oid: i32, reach: f64) {
    let Some(mover) = combat::combatant(world, npc_oid) else {
        return;
    };
    let Some(target) = combat::combatant(world, target_oid) else {
        return;
    };
    // `moveToPawn`: `if (offset < 10) offset = 10`.
    let offset = (reach as i32).max(10);
    let pawn = PawnRef {
        target_oid,
        offset,
        target_pos: (target.x, target.y, target.z),
    };
    let Some((dest_x, dest_y, dest_z, _heading)) =
        combat::pawn_destination(&mover, &target, f64::from(offset))
    else {
        chase_arrived_in_place(world, npc_oid, &pawn);
        return;
    };
    npc_geo_move(world, npc_oid, (dest_x, dest_y, dest_z), Some(pawn));
}

/// A chase whose target is already inside the offset: `moveToPawn` stores
/// the offset and the target, `moveToLocation` passes its speed/movement
/// gate and, with `distance - offset <= 0`, `notifyAction(ARRIVED)` (the
/// in-place arrival); then `moveToPawn`'s tail announces the "move" anyway —
/// `broadcastMoveToLocation()` (offset zeroed) for an NPC still on a geodata
/// route, `MoveToPawn` otherwise.
fn chase_arrived_in_place(world: &mut World, npc_oid: i32, pawn: &PawnRef) {
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = pawn.target_oid;
        ai.pawn_offset = pawn.offset;
    }
    let speed = world
        .objects
        .get_component::<Speeds>(&npc_oid)
        .map_or(0.0, Speeds::move_speed);
    if speed <= 0.0 {
        return;
    }
    super::on_npc_arrived_in_place(world, npc_oid);
    let on_route = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .is_some_and(Movement::has_next_point);
    if on_route {
        crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.pawn_offset = 0;
        }
        return;
    }
    let (Some(pos), Some(region)) = (
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) else {
        return;
    };
    broadcast_move_to_pawn(world, npc_oid, region, (pos.x, pos.y, pos.z), pawn);
}

/// The pawn a chase move is aimed at — carried down to the broadcast so a
/// direct (non-routed) move announces `MoveToPawn` the way Java's
/// `AbstractAI.moveToPawn` does.
struct PawnRef {
    target_oid: i32,
    offset: i32,
    target_pos: (i32, i32, i32),
}

/// [`move_npc_to`] on the level the NPC stands on, if the geodata lets it walk
/// straight there.
pub(crate) fn walk_if_clear(world: &mut World, npc_oid: i32, from: &Position, x: i32, y: i32) {
    let z = from.z;
    if world
        .geo_of(npc_oid)
        .can_move_to_target(from.x, from.y, z, x, y, z)
    {
        move_npc_to(world, npc_oid, x, y, z);
    }
}

/// A plain destination walk (return-home) with a `MoveToLocation` broadcast.
pub(crate) fn move_npc_to(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32) {
    npc_geo_move(world, npc_oid, (x, y, z), None);
}

/// The NPC half of `Creature.moveToLocation`, shared by every NPC walk —
/// chase, return-home, random walk (Java shares the method between players
/// and mobs; the player half lives in `position.rs`).
fn npc_geo_move(world: &mut World, npc_oid: i32, dest: (i32, i32, i32), pawn: Option<PawnRef>) {
    // `Creature.moveToLocation` bails on `isMovementDisabled()` — a rooted mob
    // stays put (and a stunned one never gets here; `think` already returned).
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    // `moveToPawn`: `_clientMovingToPawnOffset = offset; _target = pawn`;
    // `moveTo`: `_clientMovingToPawnOffset = 0`, the target kept.
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        if let Some(p) = &pawn {
            ai.target = p.target_oid;
        }
        ai.pawn_offset = pawn.as_ref().map_or(0, |p| p.offset);
    }
    let (speed, start, region) = {
        let Some(speed) = world
            .objects
            .get_component::<Speeds>(&npc_oid)
            .map(Speeds::move_speed)
        else {
            return;
        };
        let Some(pos) = maybe_position(world, npc_oid) else {
            return;
        };
        let Some(region) = region_cell_of(world, npc_oid) else {
            return;
        };
        (speed, (pos.x, pos.y, pos.z), region)
    };
    if speed <= 0.0 {
        return;
    }

    // `if ((offset > 0) || (distance < 1))` … `if ((distance < 1) || …)
    // { getAI().notifyAction(ARRIVED); return; }`: a plain move of under one
    // unit (2D) arrives at once, on or off the geodata, without a leg. A
    // flying mover's vertical-only move (`verticalMovementOnly`) measures its
    // dz instead. A chase's offset half lives in `pawn_destination`.
    if pawn.is_none() {
        let (dx, dy) = (f64::from(dest.0 - start.0), f64::from(dest.1 - start.1));
        let vertical_only = dx == 0.0
            && dy == 0.0
            && dest.2 != start.2
            && crate::game_loop::npc::npc_is_flying(world, npc_oid);
        if !vertical_only && dx.hypot(dy) < 1.0 {
            super::on_npc_arrived_in_place(world, npc_oid);
            return;
        }
    }

    let (mut x, mut y, mut z) = dest;
    // `isInsideZone(WATER) && !isInsideZone(CASTLE)`: a swimmer's move is cut
    // to 700 units along its line, and it moves off the geodata.
    let in_water = npc_in_water(world, npc_oid, start);
    if in_water {
        let (dx, dy, dz) = (
            f64::from(x - start.0),
            f64::from(y - start.1),
            f64::from(z - start.2),
        );
        let distance = dx.hypot(dy);
        if distance > 700.0 {
            let divider = 700.0 / distance;
            x = start.0 + (divider * dx) as i32;
            y = start.1 + (divider * dy) as i32;
            z = start.2 + (divider * dz) as i32;
        }
    }

    // GEODATA MOVEMENT CHECKS AND PATHFINDING — the NPC half of
    // `Creature.moveToLocation`, which Java shares between players and mobs.
    let (original_x, original_y, original_z) = (x, y, z);
    let original_distance = {
        let dx = f64::from(x - start.0);
        let dy = f64::from(y - start.1);
        (dx * dx + dy * dy).sqrt()
    };
    // Deliberate divergence: Java also skips the clamp for a monster whose
    // destination differs by more than 100 z ("Monsters can move on ledges",
    // Creature.java) — and because the skipped clamp is also what arms the
    // pathfinding fallback, a Mobius monster chasing across a big z gap
    // moves in a straight unchecked 3D line, i.e. glides through tower
    // floors. That exception is not ported: a cross-floor chase here clamps
    // like any other walk and falls back to the path worker (stairs), which
    // is the retail-faithful outcome the rest of Java's design (LOS-gated
    // aggro and engagement) clearly intends.
    // A flying NPC (`isFlying()`: the template's flag, or a flying
    // transform's) or a swimming one skips the whole geodata block and moves
    // on a 3D line. So does one whose region has no active neighbours
    // (`disregardingGeodata = region == null || !region.areNeighborsActive()`),
    // and a `FriendlyNpc` skips the clamp and the search (`PATHFINDING > 0 &&
    // !(this instanceof FriendlyNpc)`).
    let template = crate::game_loop::npc::npc_template(world, npc_oid);
    let flying = crate::game_loop::npc::npc_is_flying(world, npc_oid);
    let friendly = template.is_some_and(|t| t.type_name == "FriendlyNpc");
    let monster = template.is_some_and(data::npc_data::NpcTemplate::is_monster);
    let attackable = template.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    let neighbors_active =
        world.cfg.general.grids_always_on || super::region_active(world, npc_oid);
    let geo_block = !flying && !in_water && neighbors_active;
    let geodata = world.path_finding > 0 && geo_block && !friendly;
    // `isOnGeodataPath(currentMove)`: a re-path onto the cell the walker's
    // route already heads for is refused (`ActionFailed`, which an NPC has
    // no client for) and the route walks on; any other one takes the walker
    // off its route (`onGeodataPathIndex = -1`) before the new move.
    if geodata && same_route_cell(world, npc_oid, (original_x, original_y)) {
        rebroadcast_route(world, npc_oid);
        return;
    }
    if geodata && original_distance <= 3000.0 && !(start.2 - z > 300 && original_distance < 300.0) {
        let (vx, vy, vz) = world
            .geo_of(npc_oid)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
        x = vx;
        y = vy;
        // `if (!isPlayer()) z = destiny.getZ()` — unlike a player (who keeps
        // the z its client asked for), an NPC takes the geodata's corrected z.
        z = vz;
    }

    let dx = f64::from(x - start.0);
    let dy = f64::from(y - start.1);
    let distance = (dx * dx + dy * dy).sqrt();

    // The clamp cut the move short — the direct line is blocked, so ask the
    // path worker for a route to the *original* destination. `playable: false`
    // is Java's cheaper single-pass filter for AI movers. The move starts when
    // the reply lands in `handle_path_result`. Java's threshold is
    // `isPlayer() ? 30 : 15`; a monster also searches for a "dangerous fall"
    // (`|dz| > 100` within 500 — measured on the request, since the port
    // always clamps), and a control-blocked mover never searches.
    let dangerous_fall = monster && (original_z - start.2).abs() > 100 && original_distance < 500.0;
    if geodata
        && ((original_distance - distance) > 15.0 || dangerous_fall)
        && !abnormal::is_control_blocked(world, npc_oid)
    {
        // One outstanding request at a time: the AI re-issues a chase every
        // think (1 s), which would otherwise flood the worker with duplicates
        // for the same mob.
        if world
            .objects
            .has_component::<data::model::components::space::PathWait>(&npc_oid)
        {
            return;
        }
        let seq = world.next_path_seq();
        world
            .objects
            .add_components(&npc_oid, data::model::components::space::PathWait { seq });
        let _ = world.path.send(geo::worker::PathRequest {
            seq,
            // NPCs have no client; every client-facing send on the reply path
            // is gated on the mover being a player, so this is never read.
            client_id: 0,
            object_id: npc_oid,
            from: start,
            to: (original_x, original_y, original_z),
            playable: false,
            attackable,
            instance: crate::game_loop::helpers::instance_of(world, npc_oid),
        });
        return;
    }

    if distance < 1.0 {
        // "If no distance to go through, the movement is canceled": inside
        // the geodata block (`PATHFINDING > 0 || isPlayable()`) the walker
        // goes IDLE — a summon only when its AI target is not its owner
        // ("Do not break following owner"). A request that was under one
        // unit before the clamp arrived above; off the geodata nothing clamps.
        if geo_block
            && (world.path_finding > 0 || crate::game_loop::helpers::is_playable(world, npc_oid))
        {
            npc_move_goes_idle(world, npc_oid);
        }
        return;
    }
    begin_npc_move(
        world,
        npc_oid,
        start,
        (x, y, z),
        speed,
        flying || in_water,
        pawn,
        region,
    );
}

/// `isOnGeodataPath(currentMove)` and the destination's geodata cell
/// `(gtx, gty)` against the route's own. Leaves the route when the cell
/// differs; true when it is the same (the caller then keeps walking).
fn same_route_cell(world: &mut World, npc_oid: i32, (x, y): (i32, i32)) -> bool {
    let gtx = world.geo.get_geo_x(x);
    let gty = world.geo.get_geo_y(y);
    let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&npc_oid) else {
        return false;
    };
    let Some(gp) = m.geo_path.as_ref().filter(|gp| gp.has_next()) else {
        return false;
    };
    if gp.gtx == gtx && gp.gty == gty {
        return true;
    }
    m.geo_path = None;
    false
}

/// The tail `moveToPawn` and `moveTo` still run after a refused same-cell
/// re-path: the walker is on its route, so `broadcastMoveToLocation()`
/// (once a second at most) and `_clientMovingToPawnOffset = 0`.
fn rebroadcast_route(world: &mut World, npc_oid: i32) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.pawn_offset = 0;
    }
    let due = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .is_some_and(|Movement(m)| match m.last_broadcast_tick {
            Some(last) => world.tick.saturating_sub(last) >= 10,
            None => world.tick != m.start_tick,
        });
    if !due {
        return;
    }
    crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
    if let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&npc_oid) {
        m.last_broadcast_tick = Some(world.tick);
    }
}

/// `moveToLocation`'s `setIntention(IDLE)` for a non-player: an owned
/// summon whose AI target is not its owner `setFollowStatus(false)` and goes
/// IDLE (`summon_idle`); one heading for its owner keeps following. Any
/// other NPC goes IDLE: the port's nearest is ACTIVE with the follow stopped
/// ([`super::follow::give_up`]), plus `onIntentionIdle`'s
/// `clientStopMoving` (a walk still under way stops, `StopMove`).
fn npc_move_goes_idle(world: &mut World, npc_oid: i32) {
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, npc_oid) {
        let target = world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .map_or(0, |ai| ai.target);
        if target != owner {
            crate::game_loop::servitor::summon_idle(world, npc_oid);
        }
        return;
    }
    super::follow::give_up(world, npc_oid);
    stop_npc(world, npc_oid);
}

/// `isInsideZone(ZoneId.WATER) && !isInsideZone(ZoneId.CASTLE)` for an NPC:
/// the water state its zone check last recorded.
fn npc_in_water(world: &World, npc_oid: i32, (x, y, z): (i32, i32, i32)) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::NpcZoneCheck>(&npc_oid)
        .is_some_and(|c| c.in_water)
        && !world.data.zone_data.in_castle_zone(x, y, z)
}

/// The tail of `Creature.moveToLocation` for an NPC: store the `MoveData`,
/// arm the 2 s `ARRIVED_REVALIDATE` of a leg over 3 s, and announce it —
/// `MoveToPawn` for a chase that is a plain direct move
/// (`AbstractAI.moveToPawn`), `broadcastMoveToLocation()` for a `moveTo` (a
/// routed move announces on the path worker's reply in `start_move`). A
/// floating mover is timed over the 3D distance.
#[allow(clippy::too_many_arguments)]
fn begin_npc_move(
    world: &mut World,
    npc_oid: i32,
    start: (i32, i32, i32),
    (x, y, z): (i32, i32, i32),
    speed: f64,
    floating: bool,
    pawn: Option<PawnRef>,
    region: data::model::region::RegionKey,
) {
    let dx = f64::from(x - start.0);
    let dy = f64::from(y - start.1);
    let distance = (dx * dx + dy * dy).sqrt();
    let travel = if floating {
        let dz = f64::from(z - start.2);
        (distance * distance + dz * dz).sqrt()
    } else {
        distance
    };
    let total_ticks = ((10.0 * travel / speed).round() as i64).to_u64().max(1);
    // `ticksToMove = (int) (TICKS_PER_SECOND * distance / speed)`, which only
    // the `ARRIVED_REVALIDATE` check reads.
    let revalidate_ticks = ((10.0 * travel / speed) as i64).to_u64();
    let heading = data::model::movement::calculate_heading(dx, dy);
    let start_tick = world.tick;
    if let Some(pos) = world.objects.get_component_mut::<Position>(&npc_oid) {
        pos.heading = heading;
    }
    world.objects.add_components(
        &npc_oid,
        Movement(MoveData {
            start_x: start.0,
            start_y: start.1,
            start_z: start.2,
            dest_x: x,
            dest_y: y,
            dest_z: z,
            start_tick,
            total_ticks,
            speed,
            geo_path: None,
            progress: None,
            // `moveTo`'s `broadcastMoveToLocation()` stamps the move; a
            // chase's direct `MoveToPawn` broadcast does not.
            last_broadcast_tick: pawn.is_none().then_some(start_tick),
        }),
    );
    crate::game_loop::combat::arm_arrived_revalidate(world, npc_oid, revalidate_ticks);
    // `moveTo` announces through `broadcastMoveToLocation()`: an NPC in the
    // ATTACK or FOLLOW intention with a target sends `MoveToPawn` at the
    // offset `moveTo` just zeroed, anything else `MoveToLocation`.
    let Some(p) = pawn else {
        crate::game_loop::space::visibility::broadcast_move_to_location(world, npc_oid);
        return;
    };
    broadcast_move_to_pawn(world, npc_oid, region, start, &p);
}

/// `AbstractAI.moveToPawn`'s direct-move announcement: `MoveToPawn` from
/// `start` toward the pawn at its offset.
fn broadcast_move_to_pawn(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    start: (i32, i32, i32),
    p: &PawnRef,
) {
    let pkt = server_packets::move_to_pawn(
        npc_oid,
        p.target_oid,
        p.offset,
        start.0,
        start.1,
        start.2,
        p.target_pos.0,
        p.target_pos.1,
        p.target_pos.2,
    );
    broadcast::broadcast_near_region_in(world, region, instance_of(world, npc_oid), &pkt);
}

/// `Creature.moveToLocation`'s "No path found" branch for an NPC: the move
/// goes straight to the requested point, off the geodata
/// (`disregardingGeodata`). A chase still announces `MoveToPawn`, as it is
/// on no route. Called with the path worker's empty reply.
pub(crate) fn npc_no_path_move(world: &mut World, npc_oid: i32, to: (i32, i32, i32)) {
    if abnormal::is_movement_disabled(world, npc_oid) {
        return;
    }
    let (Some(speed), Some(pos), Some(region)) = (
        world
            .objects
            .get_component::<Speeds>(&npc_oid)
            .map(Speeds::move_speed),
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) else {
        return;
    };
    if speed <= 0.0 {
        return;
    }
    let start = (pos.x, pos.y, pos.z);
    if f64::from(to.0 - start.0).hypot(f64::from(to.1 - start.1)) < 1.0 {
        return;
    }
    // `moveToPawn` left its offset (never below 10); `moveTo` zeroed it.
    let pawn = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .filter(|ai| ai.pawn_offset != 0 && ai.target != 0)
        .map(|ai| (ai.target, ai.pawn_offset))
        .and_then(|(target_oid, offset)| {
            maybe_position(world, target_oid).map(|t| PawnRef {
                target_oid,
                offset,
                target_pos: (t.x, t.y, t.z),
            })
        });
    begin_npc_move(world, npc_oid, start, to, speed, false, pawn, region);
}
