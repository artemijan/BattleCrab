//! What a client-reported position is worth: whether the player can have got
//! there since the last report.
//!
//! **Deliberate difference from Java.** `ValidatePosition` and
//! `CannotMoveAnymore` place the player wherever the client says, so a forged
//! packet teleports anywhere, through doors and out of a root. Here every
//! report is paid for out of a distance budget that refills at the player's
//! move speed; one that costs more than is left, crosses a closed door or
//! fence, or comes from a player who cannot move is not taken.
//!
//! An honest client must never notice. The cost is measured from the last
//! accepted report *or* from the server's own position, whichever is nearer:
//! the client may round a corner the server walks straight into, and a server
//! that is stuck on wrong geodata must be able to catch up. What a forged
//! client is left with is about twice its speed and one [`STALL_SECONDS`]
//! burst.

use crate::game_loop::helpers;
use crate::game_loop::skills::abnormal;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::ReportBudget;
use data::model::components::stats::Speeds;
use data::model::ticks::ms_to_ticks;

use super::pos_of;

/// Seconds of running a player can have saved up. The client reports every
/// 1.2 s while it moves; this covers a few reports held up by a network stall
/// and delivered together.
const STALL_SECONDS: f64 = 5.0;

/// Refill over the plain move speed: the client moves by frames and rounded
/// speeds, the server counts 100 ms ticks.
const SPEED_MARGIN: f64 = 1.25;

/// Units always allowed on top (a shove, a rounding, the start of a run), and
/// the drift below which a refused report is not worth a visible correction.
const SLACK: f64 = 200.0;

/// Geodata only decides about steps longer than this many seconds of running
/// (plus [`SLACK`]): twice the report interval. Shorter ones pass whatever it
/// says, so a wrong wall in it cannot hold a player who walks on.
const WALL_SECONDS: f64 = 2.5;

/// At most one correction per this time: each one snaps and stops the
/// client's character.
const CORRECTION_INTERVAL_MS: u64 = 1_000;

/// After the server itself moved the player (a slide, a knockback, a Sayune
/// hop) the client is still flying there: a refused report is dropped without
/// a correction for this long.
const FLIGHT_MS: u64 = 3_000;

/// The z a client may report (`ValidatePosition`'s "abnormal z").
pub(crate) const Z_RANGE: std::ops::RangeInclusive<i32> = -20_000..=20_000;

type Point = (i32, i32, i32);

/// Whether a point somebody names (a click, a ground cast, a GM's
/// coordinates) is on the map. Any other is refused before it is used: near
/// the limits of `i32` a sum of coordinates turns over, and a line of sight
/// to there walks through millions of cells.
pub(crate) fn in_world((x, y, z): Point) -> bool {
    Z_RANGE.contains(&z) && data::model::region::on_region_grid(x, y)
}

fn flat_distance(a: Point, b: Point) -> f64 {
    (f64::from(b.0) - f64::from(a.0)).hypot(f64::from(b.1) - f64::from(a.1))
}

/// What getting from `a` to `b` costs: the distance on the map, or half the
/// climb when that is more, since stairs and steep slopes rise faster than
/// they advance. Going down is free (falls); so is any z in the air or in
/// water, where the server has always taken the client's.
fn cost(a: Point, b: Point, free_z: bool) -> f64 {
    let climb = if free_z {
        0.0
    } else {
        (f64::from(b.2) - f64::from(a.2)) / 2.0
    };
    flat_distance(a, b).max(climb)
}

/// The move speed, and whether z is the client's to say (flying, swimming).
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

/// Take the report of `to`, or say why not. A taken report is paid for; the
/// caller moves the player. A GM may go anywhere on the map.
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
    // A speed buff that ran out since the last report still counts for it.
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

/// The price of the report, if it can be paid and nothing shuts the way.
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
    // A last report far from where the server has the player since is from
    // before a teleport: no way back through it.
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

/// Whether a refused report of `to` gets a `ValidateLocation` now.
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

/// The server put the player at `to`: reports count from there.
pub(super) fn placed_by_server(world: &mut World, object_id: i32, to: Point) {
    let now = world.tick;
    if let Some(budget) = world.objects.get_component_mut::<ReportBudget>(&object_id) {
        if flat_distance(budget.at, to) > SLACK {
            budget.quiet_until_tick = now + ms_to_ticks(FLIGHT_MS);
        }
        budget.at = to;
    }
}

/// The z to stand at for an accepted report: below the server's it is the
/// geodata floor (as `ValidatePosition` does), not a point under the ground.
pub(crate) fn grounded_z(world: &World, object_id: i32, (x, y, z): Point) -> i32 {
    match (pos_of(world, object_id), motion(world, object_id)) {
        (Some((_, _, server_z)), Some((_, false))) if server_z > z => {
            world.geo.get_height(x, y, server_z)
        }
        _ => z,
    }
}
