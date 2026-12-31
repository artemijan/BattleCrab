use commons::number::ToNumber;

#[derive(Debug, Clone, PartialEq)]
pub struct GeoPath {
    pub points: Vec<(i32, i32, i32)>,
    pub index: usize,
    /// The last segment aims here, not at the last cell centre of the route.
    pub accurate_tx: i32,
    pub accurate_ty: i32,
    pub gtx: i32,
    pub gty: i32,
}

impl GeoPath {
    #[must_use]
    pub fn has_next(&self) -> bool {
        self.index != self.points.len() - 1
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MoveData {
    pub start_x: i32,
    pub start_y: i32,
    pub start_z: i32,
    pub dest_x: i32,
    pub dest_y: i32,
    pub dest_z: i32,
    pub start_tick: u64,
    /// The estimate at the starting speed, for the "longer than 3 s" check
    /// only; arrival does not use it.
    pub total_ticks: u64,
    /// The fallback for a mover without `Speeds`; the others use their live
    /// speed.
    pub speed: f64,
    pub geo_path: Option<GeoPath>,
    /// `(tick, x, y)` of the last update, unrounded; `None` before the first.
    pub progress: Option<(u64, f64, f64)>,
    /// Tick of the last `MoveToLocation` for this move. A `MoveToPawn` does not
    /// set it, so a direct chase resends on its first update.
    pub last_broadcast_tick: Option<u64>,
}

#[must_use]
pub fn calculate_heading(dx: f64, dy: f64) -> i32 {
    let mut angle_target = dy.atan2(dx).to_degrees();
    if angle_target < 0.0 {
        angle_target += 360.0;
    }
    (angle_target * 182.044_444_444).to_i32()
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum Position {
    Front,
    Side,
    Back,
}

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

/// The caller sends the packet. `false` = arrived, or the mover can no longer
/// move.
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
    m.progress = None;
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
