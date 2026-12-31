//! Port of `Creature.MoveData`/`Creature.updatePosition`: each tick a mover
//! covers its speed's share of the distance left to its destination (minus
//! a collision radius, as Java does), plus multi-segment route following when the move carries a geodata
//! path (`geoPath`/`onGeodataPathIndex`/`moveToNextRoutePoint`). Java's
//! `disregardingGeodata` flag is not stored: the movers that set it (an
//! inactive region, flying, water, a vehicle, no path found) skip the
//! geodata block where the move is made.
//!
//! This module holds the move's data and the pure geometry; the per-tick
//! sweep that advances every mover is
//! `game_loop::space::movement::tick`.

use commons::number::ToNumber;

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
    #[must_use]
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
    /// "longer than 3 s" check reads it; arrival is `game_loop::space::movement::tick`'s own
    /// per-tick fraction of what is left.
    pub total_ticks: u64,
    /// The speed of the last update. `game_loop::space::movement::tick` reads the mover's live speed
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
#[must_use]
pub fn calculate_heading(dx: f64, dy: f64) -> i32 {
    let mut angle_target = dy.atan2(dx).to_degrees();
    if angle_target < 0.0 {
        angle_target += 360.0;
    }
    (angle_target * 182.044_444_444).to_i32()
}

/// Port of `enums/Position` — where the attacker stands relative to the
/// target's facing (drives positional crit/hit bonuses and the proximity
/// damage bonus).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum Position {
    Front,
    Side,
    Back,
}

/// `Position.getPosition(from, to)`: compare the target's heading with the
/// from→to direction. `diff` near 0 (same facing, attacker behind) = BACK,
/// near 0x8000 (facing each other) = FRONT, the quarter-turn bands = SIDE.
#[must_use]
pub fn get_position(from_x: i32, from_y: i32, to_x: i32, to_y: i32, to_heading: i32) -> Position {
    let heading_to = calculate_heading(f64::from(to_x - from_x), f64::from(to_y - from_y));
    let diff = (to_heading - heading_to).abs();
    if (0x2000..=0x6000).contains(&diff) || u64::from((diff - 0xA000).cast_unsigned()) <= 0x4000 {
        Position::Side
    } else if u64::from((diff - 0x2000).cast_unsigned()) <= 0xC000 {
        Position::Front
    } else {
        Position::Back
    }
}

/// `Creature.moveToNextRoutePoint`, minus the packet send (the caller's job):
/// rewrite `m` in place for the next segment of its geodata path. Returns
/// false — final arrival — when there is no next route point or the mover
/// can no longer move (speed ≤ 0).
pub fn advance_route(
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
    let dx = f64::from(dest_x) - f64::from(pos.x);
    let dy = f64::from(dest_y) - f64::from(pos.y);
    let distance = (dx * dx + dy * dy).sqrt();
    m.total_ticks = (10.0 * distance / speed).to_u64();
    m.speed = speed;
    if distance != 0.0 {
        pos.heading = calculate_heading(dx, dy);
    }
    true
}
