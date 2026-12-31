//! Fence collision — the port of `FenceData.checkIfFenceBetween`, which Java
//! runs next to the door check in every geodata query. Fences come and go
//! while the server runs, so the list sits behind a lock the path worker
//! reads too.
//!
//! Java bug fixed here (**F267**): `crossLinePart`
//! takes a side of the fence for an endless line, and the crossing for good if
//! either coordinate lies within the fence. A line past a corner is thus
//! barred, though it never touches the fence. Here it must cross a side.

use std::sync::RwLock;

/// `FenceData.MAX_Z_DIFF`.
const MAX_Z_DIFF: i32 = 100;

#[derive(Debug, Clone, Copy)]
pub struct FenceShape {
    pub object_id: i32,
    pub instance: i32,
    pub min: (i32, i32),
    pub max: (i32, i32),
    pub z: i32,
}

/// The fences that bar the way right now.
#[derive(Default)]
pub struct FenceGrid {
    closed: RwLock<Vec<FenceShape>>,
}

impl FenceGrid {
    pub fn close(&self, shape: FenceShape) {
        if let Ok(mut all) = self.closed.write() {
            all.retain(|f| f.object_id != shape.object_id);
            all.push(shape);
        }
    }

    pub fn open(&self, object_id: i32) {
        if let Ok(mut all) = self.closed.write() {
            all.retain(|f| f.object_id != object_id);
        }
    }

    /// Does the way from `from` to `to` cross a closed fence of `instance`?
    /// Like Java, only the fences known to the start point's region count: a
    /// fence registers into its own region (its centre's) and the 8 around it
    /// (`WorldRegion.addVisibleObject`), so a way that starts further off
    /// passes through.
    pub fn check_between(&self, instance: i32, from: (i32, i32, i32), to: (i32, i32, i32)) -> bool {
        let region = |x: i32, y: i32| {
            (
                x >> data::model::region::REGION_SHIFT,
                y >> data::model::region::REGION_SHIFT,
            )
        };
        let start = region(from.0, from.1);
        self.closed.read().is_ok_and(|all| {
            all.iter().any(|f| {
                // `min`/`max` are the centre less/plus the same half extent.
                let home = region(
                    i32::midpoint(f.min.0, f.max.0),
                    i32::midpoint(f.min.1, f.max.1),
                );
                f.instance == instance
                    && (home.0 - start.0).abs() <= 1
                    && (home.1 - start.1).abs() <= 1
                    && f.crossed_by(from, to)
            })
        })
    }
}

impl FenceShape {
    fn crossed_by(&self, (x, y, z): (i32, i32, i32), (tx, ty, _): (i32, i32, i32)) -> bool {
        if (z - self.z).abs() >= MAX_Z_DIFF {
            return false;
        }
        let (dx, dy) = (f64::from(tx - x), f64::from(ty - y));
        // A side at `side` on one axis, from `lo` to `hi` on the other. Whoever
        // stands on the fence itself may leave it either way.
        let crosses = |at: i32, d: f64, side: i32, other: i32, od: f64, lo: i32, hi: i32| {
            if d == 0.0 {
                return false;
            }
            let t = f64::from(side - at) / d;
            let there = f64::from(other) + od * t;
            t > 0.0 && t <= 1.0 && there >= f64::from(lo) && there <= f64::from(hi)
        };
        [self.min.0, self.max.0]
            .into_iter()
            .any(|side| crosses(x, dx, side, y, dy, self.min.1, self.max.1))
            || [self.min.1, self.max.1]
                .into_iter()
                .any(|side| crosses(y, dy, side, x, dx, self.min.0, self.max.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> FenceGrid {
        let grid = FenceGrid::default();
        grid.close(FenceShape {
            object_id: 1,
            instance: 0,
            min: (0, 0),
            max: (100, 100),
            z: 0,
        });
        grid
    }

    #[test]
    fn a_fence_bars_the_way_in_out_and_through() {
        let g = grid();
        assert!(g.check_between(0, (-50, 50, 0), (50, 50, 0)), "in");
        assert!(g.check_between(0, (50, 50, 0), (50, 150, 0)), "out");
        assert!(g.check_between(0, (-50, 50, 0), (150, 60, 0)), "through");
        assert!(!g.check_between(0, (10, 10, 0), (90, 90, 0)), "inside");
        assert!(!g.check_between(0, (-50, 50, 200), (50, 50, 200)), "above");
        assert!(!g.check_between(7, (-50, 50, 0), (50, 50, 0)), "elsewhere");
        g.open(1);
        assert!(!g.check_between(0, (-50, 50, 0), (50, 50, 0)), "gone");
    }

    /// F267: past the corner, where Java saw the side's extension crossed.
    #[test]
    fn the_way_past_a_corner_is_free() {
        assert!(!grid().check_between(0, (-100, 50, 0), (50, -110, 0)));
    }
}
