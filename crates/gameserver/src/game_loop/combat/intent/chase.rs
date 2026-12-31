use super::ai_target::{
    drop_attack_intent, gone_target_spot, intends_attack, set_ai_target, set_player_idle_intention,
};
use crate::game_loop::combat::combatant;
use crate::game_loop::combat::distance_2d;
use crate::game_loop::combat::{Combatant, stationary_pawn};
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::PlayerIntent;
use data::model::components;
use data::model::movement;
use data::model::movement::MoveData;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
use network::server_packets::sm_ids;

/// The wider gate is valid only at the moments a running follow is looked at
/// (walk end, the 2 s revalidate); read every tick, chases would engage 100
/// units early.
const FOLLOW_ENGAGE_SLACK: f64 = 100.0;

/// Aiming past the reach point is what lets the chase catch a runner.
const FOLLOW_MOVING_OFFSET: i32 = 100;

const FOLLOW_MIN_OFFSET: i32 = 5;

const MOVE_TO_PAWN_MIN_OFFSET: i32 = 10;

const MOVE_TO_PAWN_TIMEOUT_TICKS: u64 = 10;

const GEODATA_REPATH_EXTRA_TICKS: u64 = 10;

const REVALIDATE_MIN_LEG_TICKS: u64 = 30;

const REVALIDATE_DELAY_TICKS: u64 = 20;

/// The follow task runs on one shared 500 ms grid; only the first pass after
/// registering is off it.
const ATTACK_FOLLOW_PERIOD_MS: u64 = 500;

fn attack_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(ATTACK_FOLLOW_PERIOD_MS))
}

const FOLLOW_ABANDON_DISTANCE: f64 = 3000.0;

pub(crate) fn stop_follow(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<components::space::Following>(&object_id);
    world
        .objects
        .remove_component::<components::space::FollowRevalidate>(&object_id);
}

pub(crate) fn arm_arrived_revalidate(world: &mut World, object_id: i32, ticks: u64) {
    if ticks > REVALIDATE_MIN_LEG_TICKS {
        world.scheduler.schedule(
            world.tick + REVALIDATE_DELAY_TICKS,
            ScheduledTask::ArrivedRevalidate { object_id },
        );
    }
}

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

/// A plain `moveToPawn` chase on a geodata route is re-aimed only at the 2 s
/// revalidate or at the route's end. True when this think must not re-aim;
/// consumes a pending revalidate.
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

/// The range gate shared by attack, cast, interact and pick-up. `true` = a move
/// is needed, retry later; `false` = in range, act now.
pub(super) fn maybe_move_to_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) -> bool {
    if offset_value < 0 {
        return false;
    }
    let Some(actor) = combatant(world, object_id) else {
        return false;
    };
    let reach = f64::from(offset_value) + actor.collision_radius + target.collision_radius;
    let distance = distance_2d(&actor, target);

    // Only a creature is followed; a gate or ground item is walked to plainly
    // and never gets the follow slack.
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
        if distance > reach + FOLLOW_ENGAGE_SLACK {
            if attack_follow_task_due(world.tick) {
                follow_step(world, object_id, target_object_id, target, follow.offset);
            }
            return true;
        }
        stop_follow(world, object_id);
        return false;
    }

    if !followable && waits_on_route(world, object_id, target_object_id) {
        return true;
    }

    if distance <= reach {
        stop_follow(world, object_id);
        return false;
    }

    // When unable to move, an attack gives up and every other intention waits.
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
    {
        drop_attack_intent(world, object_id);
        stop_follow(world, object_id);
        return true;
    }

    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(PlayerIntent::Cast { .. }))
    ) {
        let non_combat_form = crate::game_loop::admin::transforms::current_form(world, object_id)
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
        set_ai_target(world, object_id, target_object_id);
        follow_step(world, object_id, target_object_id, target, offset);
    } else {
        stop_follow(world, object_id);
        chase_pawn(world, object_id, target_object_id, target, offset);
    }
    true
}

/// The follow task's range test is 3D and centre to centre, without collision
/// radii.
pub(super) fn follow_step(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    follow_range: i32,
) {
    let Some(actor) = combatant(world, object_id) else {
        return;
    };
    let distance_3d = actor.position().distance_3d(&target.position());
    if distance_3d <= f64::from(follow_range) {
        return;
    }
    if distance_3d > FOLLOW_ABANDON_DISTANCE {
        set_player_idle_intention(world, object_id);
        return;
    }
    chase_pawn(world, object_id, target_object_id, target, follow_range);
}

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

/// `offset_value` is measured to the pawn's centre; radii belong to the range
/// test, not the destination.
pub(super) fn chase_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) {
    let offset = offset_value.max(MOVE_TO_PAWN_MIN_OFFSET);

    // While walking to the same pawn, an unchanged offset waits out 1 s before
    // a re-path, and a changed one 2 s on a geodata path.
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

    let state = components::space::MoveToPawnState {
        target_object_id,
        offset,
        timeout_tick: world.tick + MOVE_TO_PAWN_TIMEOUT_TICKS,
    };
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
        pawn_destination(&attacker, target, f64::from(offset))
    else {
        return;
    };
    let Some(start) = maybe_position(world, object_id).map(|p| (p.x, p.y, p.z)) else {
        return;
    };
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

/// `Some(destination)` to walk now; `None` when the leg went to the path worker
/// or was refused. The attack chase is only clamped, never searched.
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
    let length_to = |x: i32, y: i32| f64::from(x - start.0).hypot(f64::from(y - start.1));
    let original_distance = length_to(x, y);
    let mut distance = original_distance;
    if world.path_finding > 0 {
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
        let direct = intends_attack(world, object_id);
        let falling = start.2 - z > 300 && distance < 300.0;
        if direct || (distance <= 3000.0 && !falling) {
            let (vx, vy, _) = world
                .geo_of(object_id)
                .get_valid_location(start.0, start.1, start.2, x, y, z);
            x = vx;
            y = vy;
            distance = length_to(x, y);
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
    if distance < 3000.0 && !(start.2 - z > 300 && distance < 300.0) {
        (x, y, z) = world
            .geo_of(object_id)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
        distance = length_to(x, y);
    }
    if distance < 1.0 {
        chase_goes_idle(world, object_id);
        return None;
    }
    Some((x, y, z))
}

fn chase_goes_idle(world: &mut World, object_id: i32) {
    set_player_idle_intention(world, object_id);
    if let Some(cid) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, cid);
    }
}

/// `false` when the request was not a chase's, and the caller handles it as a
/// click's.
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
    let Some(speed) = crate::game_loop::space::position::move_speed(world, object_id) else {
        return;
    };
    if speed <= 0.0 {
        return;
    }
    let distance = f64::from(dest_x - start.0).hypot(f64::from(dest_y - start.1));
    let total_ticks = (10.0 * distance / speed).to_u64();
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

/// `None` when already within the offset. `offset_value` is measured from the
/// target's centre.
pub(crate) fn pawn_destination(
    mover: &Combatant,
    target: &Combatant,
    offset_value: f64,
) -> Option<(i32, i32, i32, i32)> {
    let dx = f64::from(target.x - mover.x);
    let dy = f64::from(target.y - mover.y);
    let dz = f64::from(target.z - mover.z);
    let distance = (dx * dx + dy * dy).sqrt();
    let offset = (offset_value - dz.abs()).max(5.0);
    if distance < 1.0 || distance - offset <= 0.0 {
        return None;
    }
    // Lands 5 units inside the offset, or rounding can leave the walker just
    // out of range in an arrive and re-path loop.
    let (sin, cos) = (dy / distance, dx / distance);
    let travel = distance - (offset - 5.0);
    let dest_x = mover.x + (travel * cos).to_i32();
    let dest_y = mover.y + (travel * sin).to_i32();
    let heading = movement::calculate_heading(dx, dy);
    Some((dest_x, dest_y, target.z, heading))
}
