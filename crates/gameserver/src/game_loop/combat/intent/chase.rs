//! The chase: `CreatureAI.maybeMoveToPawn`, the follow task, `moveToPawn` and its
//! geodata re-pathing, and the `ARRIVED_REVALIDATE` think of a long leg.

use super::ai_target::{gone_target_spot, set_ai_target, set_player_idle_intention};
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::distance_2d;
use crate::game_loop::combat::{Combatant, stationary_pawn};
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::PlayerIntent;
use data::model::components;
use data::model::movement;
use data::model::movement::MoveData;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
use network::server_packets::sm_ids;

/// Java widens the range gate by this much *while a follow is running*
/// (`maybeMoveToPawn`: "allow larger hit range when the target is moving").
/// It is only safe because Java evaluates a running follow rarely: when the
/// walk ends, and at the 2 s check of a long leg. [`maybe_move_to_pawn`] keeps
/// to those moments; reading the wider gate every tick would let every chase
/// engage 100 units early.
const FOLLOW_ENGAGE_SLACK: f64 = 100.0;

/// How much closer Java aims when the pawn is on the move
/// (`if (target.isMoving()) offset -= 100`), floored at
/// [`FOLLOW_MIN_OFFSET`]. Aiming *past* the reach point is what makes the
/// chase converge on a runner instead of trailing it at exactly reach.
const FOLLOW_MOVING_OFFSET: i32 = 100;

/// `maybeMoveToPawn`'s `if (offset < 5) offset = 5` floor.
const FOLLOW_MIN_OFFSET: i32 = 5;

/// `AbstractAI.moveToPawn`'s own, higher floor: `if (offset < 10) offset = 10`.
const MOVE_TO_PAWN_MIN_OFFSET: i32 = 10;

/// `_moveToPawnTimeout += 1000 / GameTimeTaskManager.MILLIS_IN_TICK` — the 1 s
/// window during which `moveToPawn` refuses to re-path toward the same pawn at
/// the same offset. Java's game tick is 100 ms, and so is ours.
const MOVE_TO_PAWN_TIMEOUT_TICKS: u64 = 10;

/// `else if (_actor.isOnGeodataPath() && (gameTicks < (_moveToPawnTimeout +
/// 10)))` — a *changed* offset still waits a second longer while the current
/// path came out of the pathfinder ("minimum time to calculate new route is 2
/// seconds").
const GEODATA_REPATH_EXTRA_TICKS: u64 = 10;

/// `Creature.moveToLocation`: `if ((ticksToMove * MILLIS_IN_TICK) > 3000)
/// schedule(notifyActionArrivedRevalidate, 2000)` — a leg longer than 3 s gets
/// one think 2 s in, while the walker is still on its way.
const REVALIDATE_MIN_LEG_TICKS: u64 = 30;

const REVALIDATE_DELAY_TICKS: u64 = 20;

/// `CreatureFollowTaskManager`: `schedulePriorityTaskAtFixedRate(new
/// CreatureFollowAttackTask(), 500, 500)` — the attack-follow task (the one
/// `startFollow(target, range)` registers with) runs on one server-wide 500 ms
/// grid. Only `addAttackFollow`'s immediate `follow()` call is off the grid.
///
/// It is the follow task, not the think, that re-aims a chase, so the grid
/// shapes two things: a walk that ended out of reach waits for the next grid
/// point (0–500 ms) before it is re-issued, and `moveToPawn`'s 1 s throttle is
/// only re-tested on grid points — the first re-aim after the click lands
/// 1.0–1.5 s in, every later one exactly 1 s apart.
const ATTACK_FOLLOW_PERIOD_MS: u64 = 500;

/// Whether this tick is one of [`ATTACK_FOLLOW_PERIOD_MS`]'s grid points.
fn attack_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(ATTACK_FOLLOW_PERIOD_MS))
}

/// `CreatureFollowTaskManager.follow`: past this the follow gives up entirely
/// ("if the target is too far — maybe also teleported") and the intention goes
/// idle, rather than starting a cross-map walk.
pub(super) const FOLLOW_ABANDON_DISTANCE: f64 = 3000.0;

/// `AbstractAI.stopFollow()` — drop the actor out of the follow registry.
pub(crate) fn stop_follow(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<components::space::Following>(&object_id);
    world
        .objects
        .remove_component::<components::space::FollowRevalidate>(&object_id);
}

/// `Creature.moveToLocation` / `moveToNextRoutePoint`: `if ((ticksToMove *
/// MILLIS_IN_TICK) > 3000) schedule(new NotifyAITask(this,
/// ARRIVED_REVALIDATE), 2000)` — for every leg, a player's or an NPC's.
/// `ticks` is the leg's `ticksToMove`.
pub(crate) fn arm_arrived_revalidate(world: &mut World, object_id: i32, ticks: u64) {
    if ticks > REVALIDATE_MIN_LEG_TICKS {
        world.scheduler.schedule(
            world.tick + REVALIDATE_DELAY_TICKS,
            ScheduledTask::ArrivedRevalidate { object_id },
        );
    }
}

/// `notifyActionArrivedRevalidate`: `if (isMoving()) notifyActionThink()`.
/// A player's think only reads a running follow's engage gate and a routed
/// plain chase's re-aim here (it thinks every tick otherwise), so this marks
/// them for this tick's think. An NPC thinks now
/// (`CreatureAI.onActionArrivedRevalidate` → `onActionThink`).
pub(crate) fn arrived_revalidate(world: &mut World, object_id: i32) {
    if crate::game_loop::combat::is_npc_oid(object_id) {
        crate::game_loop::npc::ai::on_npc_arrived_revalidate(world, object_id);
        return;
    }
    let Some(on_route) = world
        .objects
        .get_component::<components::space::Movement>(&object_id)
        .map(|components::space::Movement(m)| m.geo_path.is_some())
    else {
        return;
    };
    if world
        .objects
        .has_component::<components::space::Following>(&object_id)
    {
        world
            .objects
            .add_components(&object_id, components::space::FollowRevalidate);
    }
    if on_route {
        world
            .objects
            .add_components(&object_id, components::space::RouteRevalidate);
    }
}

/// A plain `moveToPawn` chase (no follow: a ground item, a door) walking the
/// geodata route its own search found (any segment, the last included).
/// Java's think re-aims it only on the player's AI events — the 2 s
/// `ARRIVED_REVALIDATE` of a leg, the arrival at the route's end — while the port's player think runs every tick, so
/// between those the think leaves the route alone: no re-aim, and no
/// `ActionFailed` for a re-aim onto the route's own cell (round 27). True
/// when this think must not re-aim; a pending revalidate is consumed.
fn waits_on_route(world: &mut World, object_id: i32, target_object_id: i32) -> bool {
    let on_route = world
        .objects
        .get_component::<components::space::Movement>(&object_id)
        .is_some_and(|components::space::Movement(m)| m.geo_path.is_some());
    let own_chase = world
        .objects
        .get_component::<components::space::MoveToPawnState>(&object_id)
        .is_some_and(|s| s.target_object_id == target_object_id);
    let revalidate = world
        .objects
        .remove_component::<components::space::RouteRevalidate>(&object_id)
        .is_some();
    on_route && own_chase && !revalidate
}

/// Port of `CreatureAI.maybeMoveToPawn(target, offsetValue)` — the one helper
/// Java runs for `thinkAttack`, `thinkCast`, `thinkInteract` and `thinkPickUp`
/// alike. Only `offsetValue` differs between them (`getPhysicalAttackRange()`,
/// `getMagicalAttackRange(skill)` = the skill's cast range, or the flat 36 of
/// the two interaction paths), which is exactly why short-range and bow
/// engagements — and attacks versus casts — must not drift apart: they are the
/// same code with a different number.
///
/// Returns `true` when a movement must be done, i.e. the caller should return
/// and retry on a later tick; `false` when the actor is in range and should act
/// now.
///
/// `target` is the caller's already-resolved pawn (the pick-up path chases a
/// ground item, which is a plain `WorldObject` with no collision radius of its
/// own — Java's `offsetWithCollision` only adds the target's radius
/// `if (target.isCreature())`).
pub(super) fn maybe_move_to_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) -> bool {
    if offset_value < 0 {
        return false; // skill radius -1: unlimited, never walk
    }
    let Some(actor) = combatant(world, object_id) else {
        return false;
    };
    let reach = offset_value as f64 + actor.collision_radius + target.collision_radius;
    let distance = distance_2d(&actor, target);

    // `target.isCreature() && !target.isDoor()` — only a creature is
    // followed. A siege gate or a ground item is walked to with a plain
    // `moveToPawn`, so it never enters the follow registry and therefore never
    // earns the hysteresis below (`isFollowing()` is false for it). A
    // creature that has left the world is still the object Java's AI holds,
    // standing at its last spot ([`gone_target_spot`]): it is followed too,
    // with the 3000 give-up and the +100 band. A gone ground item (the
    // pick-up's) is still not a creature.
    let followable = if maybe_position(world, target_object_id).is_some() {
        world
            .objects
            .has_component::<components::stats::Vitals>(&target_object_id)
            && !world
                .objects
                .has_component::<data::model::door::Door>(&target_object_id)
    } else {
        gone_target_spot(world, object_id, target_object_id).is_some()
            && !matches!(
                world
                    .objects
                    .get_component::<components::combat::Intent>(&object_id),
                Some(components::combat::Intent(PlayerIntent::PickUp { .. }))
            )
    };

    let following = world
        .objects
        .get_component::<components::space::Following>(&object_id)
        .copied()
        .filter(|f| f.target_object_id == target_object_id);
    if followable && let Some(follow) = following {
        // The port thinks every tick; Java thinks about a running follow only
        // when the walk has ended (`notifyActionArrived`, from the movement
        // manager or the follow task) or at the 2 s revalidate. In between,
        // only the follow task runs, so the walker keeps walking — even past
        // the point where the gate would already pass.
        let walking = world
            .objects
            .has_component::<components::space::Movement>(&object_id);
        let revalidate = world
            .objects
            .has_component::<components::space::FollowRevalidate>(&object_id);
        if walking && !revalidate {
            if attack_follow_task_due(world.tick) {
                follow_step(world, object_id, target_object_id, target, follow.offset);
            }
            return true;
        }
        world
            .objects
            .remove_component::<components::space::FollowRevalidate>(&object_id);
        // `if (isFollowing())`: engage anywhere inside `reach + 100`, and stop
        // following. The next think starts from the strict gate again — swing,
        // chase, swing against a fleeing target. Out of the band the think
        // itself does nothing (`return true`): the walk is re-issued by the
        // follow task at its next grid point.
        if distance > reach + FOLLOW_ENGAGE_SLACK {
            if attack_follow_task_due(world.tick) {
                follow_step(world, object_id, target_object_id, target, follow.offset);
            }
            return true;
        }
        stop_follow(world, object_id);
        return false;
    }

    // A plain chase walking its own route is not looked at between its think
    // moments, the in-range gate included: a picker crossing into reach
    // mid-route walks on to the next one (round 28).
    if !followable && waits_on_route(world, object_id, target_object_id) {
        return true;
    }

    if distance <= reach {
        stop_follow(world, object_id);
        return false;
    }

    // `isMovementDisabled() || getMoveSpeed() <= 0` — rooted, paralyzed,
    // overloaded, or simply unable to move. Java is deliberately asymmetric
    // here: an ATTACK intention gives up (`setIntention(AI_INTENTION_IDLE)`),
    // every other intention keeps standing there waiting for the block to lift.
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
    {
        if matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&object_id),
            Some(components::combat::Intent(PlayerIntent::Attack { .. }))
        ) {
            world
                .objects
                .remove_component::<components::combat::Intent>(&object_id);
        }
        stop_follow(world, object_id);
        return true;
    }

    // "while flying there is no move to cast": a player who would have to walk
    // into range to finish a cast is refused outright while transformed into a
    // **non-combat** form, rather than walked there. `checkTransformed(t ->
    // !t.isCombat())` in Java — so an untransformed player, or one in a COMBAT
    // form (89 of the 174 templates on this dist), is unaffected.
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(PlayerIntent::Cast { .. }))
    ) {
        let non_combat_form = world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .filter(|p| p.transform_id != 0)
            .and_then(|p| world.data.transforms.get(p.transform_id))
            .is_some_and(|tr| !tr.combat);
        if non_combat_form {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_sm_and_action_failed(
                    world,
                    cid,
                    sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
                    &[],
                );
            }
            return true;
        }
    }

    let mut offset = offset_value;
    if followable {
        // `startFollow(target, offset)`. A moving pawn is chased 100 units
        // deeper so the walk actually catches it.
        if world
            .objects
            .has_component::<components::space::Movement>(&target_object_id)
        {
            offset -= FOLLOW_MOVING_OFFSET;
        }
        offset = offset.max(FOLLOW_MIN_OFFSET);
        world.objects.add_components(
            &object_id,
            components::space::Following {
                target_object_id,
                offset,
            },
        );
        // `startFollow` → `setTarget(target)`.
        set_ai_target(world, object_id, target_object_id);
        // `addAttackFollow` runs `follow()` once immediately, so the walk
        // starts on this think rather than waiting for the next task period.
        follow_step(world, object_id, target_object_id, target, offset);
    } else {
        stop_follow(world, object_id);
        chase_pawn(world, object_id, target_object_id, target, offset);
    }
    true
}

/// One pass of `CreatureFollowTaskManager.follow(creature, range)` — the 500 ms
/// task that does the actual walking for a registered follow, while
/// `maybeMoveToPawn` only decides whether to engage.
///
/// Its range test is deliberately unlike the engage gate's: **3D**, and
/// **centre to centre** with no collision radii. Past
/// [`FOLLOW_ABANDON_DISTANCE`] it gives the intention up rather than start a
/// cross-map walk — Java's "if the target is too far (maybe also teleported)".
fn follow_step(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    follow_range: i32,
) {
    let Some(actor) = combatant(world, object_id) else {
        return;
    };
    let (dx, dy, dz) = (
        (target.x - actor.x) as f64,
        (target.y - actor.y) as f64,
        (target.z - actor.z) as f64,
    );
    let distance_3d = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance_3d <= follow_range as f64 {
        return; // already inside the follow range: the task does nothing
    }
    if distance_3d > FOLLOW_ABANDON_DISTANCE {
        // `ai.setIntention(IDLE)`: the walk stops too (`clientStopMoving`),
        // with no `ActionFailed`.
        set_player_idle_intention(world, object_id);
        return;
    }
    chase_pawn(world, object_id, target_object_id, target, follow_range);
}

/// [`maybe_move_to_pawn`] with the pawn resolved from the store — the shape
/// every caller but the ground-item pick-up path wants.
pub(super) fn maybe_move_to_pawn_oid(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    offset_value: i32,
) -> bool {
    let Some(target) = combatant(world, target_object_id) else {
        return false;
    };
    maybe_move_to_pawn(world, object_id, target_object_id, &target, offset_value)
}

/// `AbstractAI.moveToPawn(pawn, offsetValue)` — walk to `offset_value` of the
/// pawn's **centre** (collision radii belong to the range *test*, not to the
/// destination) and broadcast `MoveToPawn` carrying that same raw offset.
///
/// The NPC chase (`AttackableAI.thinkAttack`) reaches `moveToLocation` through
/// its own call and deliberately *does* pass a radii-inclusive range, so the
/// radii question lives at the call sites, not here.
///
/// The leg goes through the player half of `moveToLocation`'s geodata block
/// ([`chase_geodata`]): the attack chase is clamped, the others search.
pub(super) fn chase_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) {
    // `if (offset < 10) offset = 10;` — `moveToPawn`'s own floor, one notch
    // above `maybeMoveToPawn`'s 5.
    let offset = offset_value.max(MOVE_TO_PAWN_MIN_OFFSET);

    // "prevent possible extra calls to this function, also don't send
    // movetopawn packets too often": while already walking toward this same
    // pawn, a re-path at an unchanged offset waits out the 1 s timeout, and a
    // *changed* offset still waits 2 s if the current path came from geodata.
    if world
        .objects
        .has_component::<components::space::Movement>(&object_id)
        && let Some(state) = world
            .objects
            .get_component::<components::space::MoveToPawnState>(&object_id)
            .copied()
        && state.target_object_id == target_object_id
    {
        let on_geodata_path = world
            .objects
            .get_component::<components::space::Movement>(&object_id)
            .is_some_and(|components::space::Movement(m)| m.geo_path.is_some());
        if state.offset == offset {
            if world.tick < state.timeout_tick {
                return;
            }
        } else if on_geodata_path && world.tick < state.timeout_tick + GEODATA_REPATH_EXTRA_TICKS {
            return;
        }
    }

    // "Set AI movement data", ahead of the move: `_clientMovingToPawnOffset
    // = offset; _target = pawn; _moveToPawnTimeout = gameTicks + 1000 /
    // MILLIS_IN_TICK` — Java's game tick is 100 ms, the same as ours.
    let state = components::space::MoveToPawnState {
        target_object_id,
        offset,
        timeout_tick: world.tick + MOVE_TO_PAWN_TIMEOUT_TICKS,
    };
    // One path search at a time toward the same pawn: the think runs every
    // tick, and Java's search is synchronous (it never has one in flight).
    if world
        .objects
        .has_component::<components::space::PathWait>(&object_id)
        && world
            .objects
            .get_component::<components::space::MoveToPawnState>(&object_id)
            .is_some_and(|s| s.target_object_id == target_object_id && s.offset == offset)
    {
        return;
    }
    world.objects.add_components(&object_id, state);
    set_ai_target(world, object_id, target_object_id);

    let Some(attacker) = combatant(world, object_id) else {
        return;
    };
    let Some((dest_x, dest_y, dest_z, heading)) =
        pawn_destination(&attacker, target, offset as f64)
    else {
        return;
    };
    let Some(start) = maybe_position(world, object_id).map(|p| (p.x, p.y, p.z)) else {
        return;
    };
    // A chase is never a keyboard walk (F269).
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
    {
        p.cursor_key_movement = false;
    }
    let Some(dest) = chase_geodata(world, object_id, start, (dest_x, dest_y, dest_z)) else {
        return;
    };
    begin_chase_move(
        world,
        object_id,
        start,
        dest,
        heading,
        target_object_id,
        target,
        offset,
    );
}

/// The player half of `Creature.moveToLocation`'s geodata block for a
/// `moveToPawn` leg. `Some(destination)` to walk now, `None` when the leg
/// went to the path worker or was refused.
///
/// The attack chase is Java's `directMove` (`isPlayer() && intention ==
/// ATTACK`): its destination is clamped by `getValidLocation` and it never
/// searches. Every other chase (cast, follow, pick-up, talk) is clamped
/// unless it is over 3000 away or a fall, and searches when the clamp cut
/// more than 30 units off; the reply lands in [`take_chase_path_reply`].
/// Then "Verify destination" takes `getValidLocation`'s x, y and z, and a
/// leg the clamps left under 1 unit sets the intention to IDLE.
fn chase_geodata(
    world: &mut World,
    object_id: i32,
    start: (i32, i32, i32),
    dest: (i32, i32, i32),
) -> Option<(i32, i32, i32)> {
    let flying = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(data::model::Player::is_flying);
    let in_vehicle = world
        .objects
        .has_component::<data::model::boat::InVehicle>(&object_id);
    if flying || position::move_to::is_in_water(world, object_id) || in_vehicle {
        return Some(dest);
    }
    let (mut x, mut y, mut z) = dest;
    let dist = |x: i32, y: i32| f64::from(x - start.0).hypot(f64::from(y - start.1));
    let original_distance = dist(x, y);
    let mut distance = original_distance;
    if world.path_finding > 0 {
        // "isOnGeodataPath": a re-aim onto the cell the current route already
        // heads for is refused; any other one leaves the route.
        let gtx = world.geo.get_geo_x(dest.0);
        let gty = world.geo.get_geo_y(dest.1);
        let mut same_cell = false;
        if let Some(components::space::Movement(m)) = world
            .objects
            .get_component_mut::<components::space::Movement>(&object_id)
            && let Some(gp) = &m.geo_path
            && gp.has_next()
        {
            same_cell = gp.gtx == gtx && gp.gty == gty;
            if !same_cell {
                m.geo_path = None;
            }
        }
        if same_cell {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_action_failed(world, cid);
            }
            return None;
        }
        let direct = matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&object_id),
            Some(components::combat::Intent(PlayerIntent::Attack { .. }))
        );
        let falling = start.2 - z > 300 && distance < 300.0;
        if direct || (distance <= 3000.0 && !falling) {
            // `if (!isPlayer()) z = destination.getZ()`: the player keeps z.
            let (vx, vy, _) = world
                .geo_of(object_id)
                .get_valid_location(start.0, start.1, start.2, x, y, z);
            x = vx;
            y = vy;
            distance = dist(x, y);
        }
        if !direct
            && original_distance - distance > 30.0
            && !crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        {
            let seq = world.next_path_seq();
            world
                .objects
                .add_components(&object_id, components::space::PathWait { seq });
            let _ = world.path.send(geo::worker::PathRequest {
                seq,
                client_id: helpers::client_for_player(world, object_id).unwrap_or(0),
                object_id,
                from: start,
                to: dest,
                playable: true,
                attackable: false,
                instance: helpers::instance_of(world, object_id),
            });
            return None;
        }
    }
    // "Verify destination when using mouse movement and no path is found."
    if distance < 3000.0 && !(start.2 - z > 300 && distance < 300.0) {
        (x, y, z) = world
            .geo_of(object_id)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
        distance = dist(x, y);
    }
    if distance < 1.0 {
        chase_goes_idle(world, object_id);
        return None;
    }
    Some((x, y, z))
}

/// `moveToLocation`'s "no distance to go through" for a player:
/// `setIntention(IDLE)` (the walk and the auto-attack stop) and
/// `ActionFailed`.
fn chase_goes_idle(world: &mut World, object_id: i32) {
    set_player_idle_intention(world, object_id);
    if let Some(cid) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, cid);
    }
}

/// The path worker's reply to a player chase's search (`PathEvent`, through
/// `handle_path_result`). `false` when the request was not a chase's (the
/// last move order was a `moveTo`, which zeroed the offset), and the caller
/// handles it as a click's.
///
/// With a route the caller starts it (`MoveToLocation`), and `moveToPawn`
/// zeroes the offset (`_clientMovingToPawnOffset = 0`), which is what holds
/// a changed-offset re-aim back 2 s on a route. With none the chase goes
/// straight, through "Verify destination", and announces `MoveToPawn`.
pub(crate) fn take_chase_path_reply(
    world: &mut World,
    object_id: i32,
    to: (i32, i32, i32),
    routed: bool,
) -> bool {
    let Some(state) = world
        .objects
        .get_component::<components::space::MoveToPawnState>(&object_id)
        .copied()
        .filter(|s| s.offset != 0)
    else {
        return false;
    };
    if routed {
        if let Some(s) = world
            .objects
            .get_component_mut::<components::space::MoveToPawnState>(&object_id)
        {
            s.offset = 0;
        }
        return false;
    }
    let Some(start) = maybe_position(world, object_id).map(|p| (p.x, p.y, p.z)) else {
        return true;
    };
    // A ground item is a plain `WorldObject`: only its position is read. A
    // target gone from the world is walked to at its last spot.
    let Some(target) = combatant(world, state.target_object_id)
        .or_else(|| maybe_position(world, state.target_object_id).map(|p| stationary_pawn(&p)))
        .or_else(|| gone_target_spot(world, object_id, state.target_object_id))
    else {
        return true;
    };
    let (mut x, mut y, mut z) = to;
    let distance = f64::from(x - start.0).hypot(f64::from(y - start.1));
    if distance < 3000.0 && !(start.2 - z > 300 && distance < 300.0) {
        (x, y, z) = world
            .geo_of(object_id)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
    }
    if f64::from(x - start.0).hypot(f64::from(y - start.1)) < 1.0 {
        chase_goes_idle(world, object_id);
        return true;
    }
    let heading = movement::calculate_heading(f64::from(to.0 - start.0), f64::from(to.1 - start.1));
    begin_chase_move(
        world,
        object_id,
        start,
        (x, y, z),
        heading,
        state.target_object_id,
        &target,
        state.offset,
    );
    true
}

/// The tail of a player's `moveToPawn` leg on no route: store the move, arm
/// the 2 s revalidate of a leg over 3 s, and broadcast `MoveToPawn` with
/// the raw offset.
#[allow(clippy::too_many_arguments)]
fn begin_chase_move(
    world: &mut World,
    object_id: i32,
    start: (i32, i32, i32),
    (dest_x, dest_y, dest_z): (i32, i32, i32),
    heading: i32,
    target_object_id: i32,
    target: &Combatant,
    offset: i32,
) {
    let Some(speed) = world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .map(components::stats::Speeds::move_speed)
    else {
        return;
    };
    if speed <= 0.0 {
        return;
    }
    let distance = f64::from(dest_x - start.0).hypot(f64::from(dest_y - start.1));
    // `ticksToMove = (int) (TICKS_PER_SECOND * distance / speed)`.
    let total_ticks = (10.0 * distance / speed) as u64;
    let start_tick = world.tick;
    arm_arrived_revalidate(world, object_id, total_ticks);
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    world.objects.add_components(
        &object_id,
        components::space::Movement(MoveData {
            start_x: start.0,
            start_y: start.1,
            start_z: start.2,
            dest_x,
            dest_y,
            dest_z,
            start_tick,
            total_ticks,
            speed,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    let pkt = server_packets::move_to_pawn(
        object_id,
        target_object_id,
        offset,
        start.0,
        start.1,
        start.2,
        target.x,
        target.y,
        target.z,
    );
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

/// `Creature.moveToLocation`'s offset handling: the point `offset_value − 5`
/// from the target on the mover→target line, plus the facing heading. `None`
/// when the walk is already over — Java notifies `EVT_ARRIVED` and returns
/// without moving whenever `distance − offset <= 0`.
///
/// `offset_value` is a distance from the target's **centre**; whether collision
/// radii were folded into it is the caller's business (`maybeMoveToPawn` keeps
/// them out, `AttackableAI.thinkAttack` puts them in).
pub(crate) fn pawn_destination(
    mover: &Combatant,
    target: &Combatant,
    offset_value: f64,
) -> Option<(i32, i32, i32, i32)> {
    let dx = (target.x - mover.x) as f64;
    let dy = (target.y - mover.y) as f64;
    let dz = (target.z - mover.z) as f64;
    let distance = (dx * dx + dy * dy).sqrt();
    // "approximation for moving closer when z coordinates are different" — a
    // target up a slope is walked to more tightly, since part of the offset is
    // spent on the height difference the 2D geometry can't see.
    let offset = (offset_value - dz.abs()).max(5.0);
    if distance < 1.0 || distance - offset <= 0.0 {
        return None;
    }
    // Land 5 units inside the offset (Java: "due to rounding error, we have to
    // move a bit closer to be in range") — aiming at the exact boundary can
    // round to a point just outside it, wedging the chase in an arrive/re-path
    // loop that never satisfies the range gate. Java's own arithmetic:
    // `distance -= (offset - 5); x = curX + (int) (distance * cos)`, the
    // offset destination truncated toward zero.
    let (sin, cos) = (dy / distance, dx / distance);
    let travel = distance - (offset - 5.0);
    let dest_x = mover.x + (travel * cos) as i32;
    let dest_y = mover.y + (travel * sin) as i32;
    let heading = movement::calculate_heading(dx, dy);
    Some((dest_x, dest_y, target.z, heading))
}
