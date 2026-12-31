//! A client-reported position is taken only if paid from a distance budget that
//! refills at move speed, so forged packets cannot teleport. An honest client
//! must never notice: cost is measured from the last accepted report or the
//! server's position, whichever is nearer.

use crate::game_loop::helpers;
use crate::game_loop::skills::abnormal;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::ReportBudget;
use data::model::components::stats::Speeds;
use data::model::ticks::ms_to_ticks;

use super::pos_of;

/// Seconds of running a player can save up, to cover reports delayed by a
/// network stall (the client reports every 1.2 s).
const STALL_SECONDS: f64 = 5.0;

/// Refill above plain move speed: the client's frame and speed rounding differs
/// from the server's 100 ms ticks.
const SPEED_MARGIN: f64 = 1.25;

/// Units always allowed on top, and the drift below which a refused report gets
/// no correction.
const SLACK: f64 = 200.0;

/// Geodata judges only steps longer than this many seconds of running (plus
/// `SLACK`), so a wrong wall in it cannot hold a walking player.
const WALL_SECONDS: f64 = 2.5;

/// Each correction snaps and stops the client's character.
const CORRECTION_INTERVAL_MS: u64 = 1_000;

/// After a server-made slide or hop the client is still flying: refused reports
/// get no correction for this long.
const FLIGHT_MS: u64 = 3_000;

pub(crate) const Z_RANGE: std::ops::RangeInclusive<i32> = -20_000..=20_000;

type Point = (i32, i32, i32);

/// Refuse off-map points before use: near the `i32` limits coordinate sums
/// overflow and line of sight walks millions of cells.
pub(crate) fn in_world((x, y, z): Point) -> bool {
    Z_RANGE.contains(&z) && data::model::region::on_region_grid(x, y)
}

fn flat_distance(a: Point, b: Point) -> f64 {
    (f64::from(b.0) - f64::from(a.0)).hypot(f64::from(b.1) - f64::from(a.1))
}

/// Cost is the map distance, or half the climb if larger (stairs rise faster
/// than they advance). Going down, in air and in water, z is free.
fn cost(a: Point, b: Point, free_z: bool) -> f64 {
    let climb = if free_z {
        0.0
    } else {
        (f64::from(b.2) - f64::from(a.2)) / 2.0
    };
    flat_distance(a, b).max(climb)
}

/// Returns the move speed, and whether z is the client's to say.
fn motion(world: &World, object_id: i32) -> Option<(f64, bool)> {
    let speeds = world.objects.get_component::<Speeds>(&object_id)?;
    let flying = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying);
    Some((speeds.move_speed().max(0.0), flying || speeds.swimming))
}

fn cannot_move(world: &World, object_id: i32) -> bool {
    helpers::is_dead(world, object_id)
        || abnormal::is_movement_disabled(world, object_id)
        || crate::game_loop::character::sit_stand::is_sitting(world, object_id)
}

pub(crate) fn accept(world: &mut World, object_id: i32, to: Point) -> Result<(), &'static str> {
    if !in_world(to) {
        return Err("off the map");
    }
    if helpers::is_gm(world, object_id) {
        return Ok(());
    }
    let (Some(server), Some((speed, free_z))) =
        (pos_of(world, object_id), motion(world, object_id))
    else {
        return Ok(());
    };

    let previous = world
        .objects
        .get_component::<ReportBudget>(&object_id)
        .copied();
    let fastest = previous.map_or(speed, |b| b.speed.max(speed));
    let full = fastest * STALL_SECONDS + SLACK;
    let mut budget = previous.unwrap_or(ReportBudget {
        at: server,
        distance: full,
        speed,
        refilled_tick: world.tick,
        quiet_until_tick: 0,
    });
    let seconds =
        world.tick.saturating_sub(budget.refilled_tick).to_f64() / ms_to_ticks(1_000u64).to_f64();
    budget.distance = (budget.distance + seconds * fastest * SPEED_MARGIN).min(full);
    budget.refilled_tick = world.tick;
    budget.speed = speed;

    let verdict = judge(world, object_id, &budget, (server, to), (fastest, free_z));
    if let Ok(paid) = verdict {
        budget.distance -= paid;
        budget.at = to;
    }
    world.objects.add_components(&object_id, budget);
    verdict.map(|_| ())
}

fn judge(
    world: &World,
    object_id: i32,
    budget: &ReportBudget,
    (server, to): (Point, Point),
    (speed, free_z): (f64, bool),
) -> Result<f64, &'static str> {
    if cannot_move(world, object_id) {
        return Err("movement disabled");
    }
    let mut price = cost(server, to, free_z);
    // A last report far from the server's position predates a teleport, so it
    // gives no way back.
    if flat_distance(budget.at, server) <= 2.0 * (speed * STALL_SECONDS + SLACK) {
        price = price.min(cost(budget.at, to, free_z));
    }
    if price > budget.distance {
        return Err("too far for the time");
    }
    let geo = world.geo_of(object_id);
    let instance = helpers::instance_of(world, object_id);
    if geo.doors.check_doors_between(instance, server, to, false)
        || geo.fences.check_between(instance, server, to)
    {
        return Err("closed door or fence");
    }
    let walkable = |a: Point| geo.can_move_to_target(a.0, a.1, a.2, to.0, to.1, to.2);
    if !free_z && price > speed * WALL_SECONDS + SLACK && !walkable(server) && !walkable(budget.at)
    {
        return Err("long step through a wall");
    }
    Ok(price)
}

pub(crate) fn correction_due(world: &mut World, object_id: i32, to: Point) -> bool {
    let (Some(server), Some((_, free_z))) = (pos_of(world, object_id), motion(world, object_id))
    else {
        return false;
    };
    let now = world.tick;
    let Some(budget) = world.objects.get_component_mut::<ReportBudget>(&object_id) else {
        return false;
    };
    if now < budget.quiet_until_tick || cost(server, to, free_z) <= SLACK {
        return false;
    }
    budget.quiet_until_tick = now + ms_to_ticks(CORRECTION_INTERVAL_MS);
    true
}

pub(super) fn placed_by_server(world: &mut World, object_id: i32, to: Point) {
    let now = world.tick;
    if let Some(budget) = world.objects.get_component_mut::<ReportBudget>(&object_id) {
        if flat_distance(budget.at, to) > SLACK {
            budget.quiet_until_tick = now + ms_to_ticks(FLIGHT_MS);
        }
        budget.at = to;
    }
}

/// A z below the server's is raised to the geodata floor.
pub(crate) fn grounded_z(world: &World, object_id: i32, (x, y, z): Point) -> i32 {
    match (pos_of(world, object_id), motion(world, object_id)) {
        (Some((_, _, server_z)), Some((_, false))) if server_z > z => {
            world.geo.get_height(x, y, server_z)
        }
        _ => z,
    }
}
