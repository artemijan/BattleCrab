//! Fence collision: the port of `FenceData.checkIfFenceBetween`, which Java
//! runs at the head of `GeoEngine.canSeeTarget` / `getValidLocation` /
//! `canMoveToTarget`, right after the door check.
//!
//! Unlike doors, fences come and go at runtime (`//addfence`,
//! `//removefence`, `//setfencestate`), so the grid sits behind a lock.
//! [`FenceGrid::is_empty`] gates the query hot path, so a world with no fence
//! never touches it.
//!
//! Java's quirks, kept as written:
//!
//! - **The segment is tested against the region of its start point**, and
//!   each fence is listed in its own region and the eight around it (Java
//!   `WorldRegion.addVisibleObject`).
//! - **`crossLinePart` asks for either coordinate in range, not both**: a
//!   line crossing an edge's *extension* counts when the crossing's x, or
//!   its y, falls inside the fence's box.
//! - **The z test uses the start point's z only**, within 100 of the fence's
//!   z (exclusive).
//! - A segment wholly inside the fence (strictly) never crosses it.
//!
//! **Instances:** the port's geo queries carry no instance (the door check
//! has none either), so every query asks for instance 0 and a fence placed
//! inside an instance never blocks.

use std::collections::HashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// `FenceData.MAX_Z_DIFF`.
const MAX_Z_DIFF: i32 = 100;

/// One fence's collision box (Java `Fence`'s `_xMin` … `_yMax`, z, instance
/// and whether its state is `isGeodataEnabled`).
#[derive(Clone, Copy, Debug)]
pub struct FenceShape {
    pub object_id: i32,
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    pub z: i32,
    pub instance_id: i32,
    pub geodata: bool,
    /// The spawn region (`world::REGION_SHIFT`) the shape was listed around.
    region: (i32, i32),
}

impl FenceShape {
    /// Java `new Fence(x, y, …)`: the box is `width / 2` and `length / 2`
    /// either side of the spawn point, in integer division.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        object_id: i32,
        x: i32,
        y: i32,
        z: i32,
        width: i32,
        length: i32,
        instance_id: i32,
        geodata: bool,
    ) -> Self {
        Self {
            object_id,
            x_min: x - (width / 2),
            x_max: x + (width / 2),
            y_min: y - (length / 2),
            y_max: y + (length / 2),
            z,
            instance_id,
            geodata,
            region: (
                x >> crate::world::REGION_SHIFT,
                y >> crate::world::REGION_SHIFT,
            ),
        }
    }
}

#[derive(Default)]
pub struct FenceGrid {
    /// Region cell → the fences listed there (Java `WorldRegion._fences`).
    by_region: RwLock<HashMap<(i32, i32), Vec<FenceShape>>>,
    /// Fences in the world; 0 skips the lock.
    count: AtomicUsize,
}

impl FenceGrid {
    pub fn is_empty(&self) -> bool {
        self.count.load(Ordering::Relaxed) == 0
    }

    /// `WorldRegion.addVisibleObject` for a fence: its region and the eight
    /// surrounding ones.
    pub fn add(&self, shape: FenceShape) {
        let mut map = self.by_region.write().unwrap();
        for dx in -1..=1 {
            for dy in -1..=1 {
                map.entry((shape.region.0 + dx, shape.region.1 + dy))
                    .or_default()
                    .push(shape);
            }
        }
        self.count.fetch_add(1, Ordering::Relaxed);
    }

    /// `WorldRegion.removeVisibleObject` for a fence.
    pub fn remove(&self, object_id: i32) {
        let mut map = self.by_region.write().unwrap();
        let mut found = false;
        for list in map.values_mut() {
            let before = list.len();
            list.retain(|s| s.object_id != object_id);
            found |= list.len() != before;
        }
        map.retain(|_, list| !list.is_empty());
        if found {
            self.count.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// `Fence.setState`: whether the new state `isGeodataEnabled`.
    pub fn set_geodata(&self, object_id: i32, geodata: bool) {
        let mut map = self.by_region.write().unwrap();
        for list in map.values_mut() {
            for s in list.iter_mut().filter(|s| s.object_id == object_id) {
                s.geodata = geodata;
            }
        }
    }

    /// `FenceData.checkIfFenceBetween`.
    #[allow(clippy::too_many_arguments)]
    pub fn check_fence_between(
        &self,
        x: i32,
        y: i32,
        z: i32,
        tx: i32,
        ty: i32,
        _tz: i32,
        instance_id: i32,
    ) -> bool {
        if self.is_empty() {
            return false;
        }
        let map = self.by_region.read().unwrap();
        let Some(fences) = map.get(&(
            x >> crate::world::REGION_SHIFT,
            y >> crate::world::REGION_SHIFT,
        )) else {
            return false;
        };
        for fence in fences {
            if !fence.geodata || fence.instance_id != instance_id {
                continue;
            }
            let (x_min, x_max, y_min, y_max) = (fence.x_min, fence.x_max, fence.y_min, fence.y_max);
            if (x < x_min && tx < x_min)
                || (x > x_max && tx > x_max)
                || (y < y_min && ty < y_min)
                || (y > y_max && ty > y_max)
            {
                continue;
            }
            if x > x_min
                && tx > x_min
                && x < x_max
                && tx < x_max
                && y > y_min
                && ty > y_min
                && y < y_max
                && ty < y_max
            {
                continue;
            }
            let edge = |x1: i32, y1: i32, x2: i32, y2: i32| {
                cross_line_part(
                    f64::from(x1),
                    f64::from(y1),
                    f64::from(x2),
                    f64::from(y2),
                    f64::from(x),
                    f64::from(y),
                    f64::from(tx),
                    f64::from(ty),
                    (
                        f64::from(x_min),
                        f64::from(y_min),
                        f64::from(x_max),
                        f64::from(y_max),
                    ),
                )
            };
            if (edge(x_min, y_min, x_max, y_min)
                || edge(x_max, y_min, x_max, y_max)
                || edge(x_max, y_max, x_min, y_max)
                || edge(x_min, y_max, x_min, y_min))
                && z > fence.z - MAX_Z_DIFF
                && z < fence.z + MAX_Z_DIFF
            {
                return true;
            }
        }
        false
    }
}

/// `FenceData.crossLinePart`: the lines' crossing point, then the x **or**
/// the y of it inside the box.
#[allow(clippy::too_many_arguments)]
fn cross_line_part(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
    x4: f64,
    y4: f64,
    (x_min, y_min, x_max, y_max): (f64, f64, f64, f64),
) -> bool {
    let Some((x_cross, y_cross)) = intersection(x1, y1, x2, y2, x3, y3, x4, y4) else {
        return false;
    };
    (x_cross <= x_max && x_cross >= x_min) || (y_cross <= y_max && y_cross >= y_min)
}

/// `FenceData.intersection`: where the two (infinite) lines cross, `None`
/// for parallel ones.
#[allow(clippy::too_many_arguments)]
fn intersection(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
    x4: f64,
    y4: f64,
) -> Option<(f64, f64)> {
    let d = ((x1 - x2) * (y3 - y4)) - ((y1 - y2) * (x3 - x4));
    if d == 0.0 {
        return None;
    }
    let xi = (((x3 - x4) * ((x1 * y2) - (y1 * x2))) - ((x1 - x2) * ((x3 * y4) - (y3 * x4)))) / d;
    let yi = (((y3 - y4) * ((x1 * y2) - (y1 * x2))) - ((y1 - y2) * ((x3 * y4) - (y3 * x4)))) / d;
    Some((xi, yi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(geodata: bool) -> FenceGrid {
        let g = FenceGrid::default();
        // A 100×100 box around (0, 0): x and y in -50..=50.
        g.add(FenceShape::new(1, 0, 0, 0, 100, 100, 0, geodata));
        g
    }

    #[test]
    fn a_closed_fence_blocks_a_line_through_it() {
        let g = grid(true);
        assert!(g.check_fence_between(-200, 0, 0, 200, 0, 0, 0));
        // Walking out from inside crosses an edge too.
        assert!(g.check_fence_between(0, 0, 0, 200, 0, 0, 0));
    }

    #[test]
    fn open_wrong_instance_inside_and_far_z_pass() {
        assert!(!grid(false).check_fence_between(-200, 0, 0, 200, 0, 0, 0));
        let g = grid(true);
        assert!(!g.check_fence_between(-200, 0, 0, 200, 0, 0, 5));
        assert!(!g.check_fence_between(-10, -10, 0, 10, 10, 0, 0));
        assert!(!g.check_fence_between(-200, 0, 100, 200, 0, 0, 0));
        assert!(!g.check_fence_between(-200, 200, 0, 200, 200, 0, 0));
    }

    #[test]
    fn removal_and_state_change_reach_every_region_copy() {
        let g = grid(true);
        g.set_geodata(1, false);
        assert!(!g.check_fence_between(-200, 0, 0, 200, 0, 0, 0));
        g.set_geodata(1, true);
        g.remove(1);
        assert!(g.is_empty());
        assert!(!g.check_fence_between(-200, 0, 0, 200, 0, 0, 0));
    }
}
