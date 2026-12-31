use crate::game_loop::world::World;
use data::model::components::space::{Collision, Position};

pub fn position_of(world: &World, oid: i32) -> Option<(i32, i32, i32)> {
    world.comp_opt::<Position>(oid).map(|p| (p.x, p.y, p.z))
}
pub fn distance_2d(world: &World, a: i32, b: i32) -> Option<f64> {
    let (ax, ay, _) = position_of(world, a)?;
    let (bx, by, _) = position_of(world, b)?;
    Some(distance_2d_xy(ax, ay, bx, by))
}

/// `Util.calculateDistance(…, includeZAxis = true)` — what an NPC's cast-range
/// gate measures.
pub fn distance_3d(world: &World, a: i32, b: i32) -> Option<f64> {
    let (ax, ay, az) = position_of(world, a)?;
    let (bx, by, bz) = position_of(world, b)?;
    Some(dist3d_xyz(ax, ay, az, bx, by, bz))
}

/// `Util.checkIfInRange(range, a, b, includeZAxis = false)` — the flat-range
/// gate, **inclusive** of `range`.
///
/// `false` when either object has left the world, which every caller wants: a
/// departed object is not in range of anything.
///
/// Note the axis: this deliberately ignores z, so a target directly overhead
/// counts as near. Reach for [`within_3d`] where height matters.
pub fn within_2d(world: &World, a: i32, b: i32, range: f64) -> bool {
    distance_2d(world, a, b).is_some_and(|d| d <= range)
}

/// `Util.checkIfInRange(range, a, b, includeZAxis = true)` — the [`within_2d`]
/// counterpart that measures height too, inclusive of `range`.
///
/// Callers needing a *strict* `<` keep their own comparison: Java is not
/// consistent about the boundary, and `death::resurrect` in particular ports
/// `calculateDistance3D(this) < ALT_PARTY_RANGE`.
pub fn within_3d(world: &World, a: i32, b: i32, range: f64) -> bool {
    distance_3d(world, a, b).is_some_and(|d| d <= range)
}

/// [`within_2d`] measured against a bare point instead of a second object —
/// the "everyone standing within `range` of this spot" gate that radius sweeps
/// (admin effects, boss aggro counts, loot distribution) each spelled out by
/// hand.
///
/// `false` when the object has left the world, same as [`within_2d`].
pub fn within_2d_xy(world: &World, oid: i32, x: i32, y: i32, range: f64) -> bool {
    position_of(world, oid).is_some_and(|(ox, oy, _)| distance_2d_xy(ox, oy, x, y) <= range)
}

/// [`within_3d`] measured against a bare point — the height-aware twin of
/// [`within_2d_xy`], for the sweeps whose origin is a captured `Position`
/// rather than a live object.
///
/// `false` when the object has left the world, same as [`within_3d`].
pub fn within_3d_xyz(world: &World, oid: i32, x: i32, y: i32, z: i32, range: f64) -> bool {
    position_of(world, oid).is_some_and(|(ox, oy, oz)| dist3d_xyz(ox, oy, oz, x, y, z) <= range)
}

/// In `f64` before the subtraction: a point named by a client can be further
/// off than an `i32` counts.
pub fn dist3d_xyz(x1: i32, y1: i32, z1: i32, x2: i32, y2: i32, z2: i32) -> f64 {
    let axis = |a: i32, b: i32| (f64::from(b) - f64::from(a)).powi(2);
    (axis(x1, x2) + axis(y1, y2) + axis(z1, z2)).sqrt()
}

pub fn distance_2d_xy(tx: i32, ty: i32, cx: i32, cy: i32) -> f64 {
    dist3d_xyz(cx, cy, 0, tx, ty, 0)
}

/// [`within_3d`] widened by both objects' collision radii before comparing —
/// Java's `Creature.isInsideRadius3D` as the interaction gates use it
/// (`MathUtil.calculateDistance` against `range + this.collisionRadius +
/// target.collisionRadius`). A plain [`within_3d`] under-reaches for fat
/// NPCs.
pub fn within_3d_collision(world: &World, a: i32, b: i32, range: f64) -> bool {
    let reach = range + collision_radius(world, a) + collision_radius(world, b);
    distance_3d(world, a, b).is_some_and(|d| d <= reach)
}

/// `getCollisionRadius()`; 0 for an object without a body.
pub(crate) fn collision_radius(world: &World, oid: i32) -> f64 {
    world.comp_or(oid, 0.0, |c: &Collision| c.radius)
}
