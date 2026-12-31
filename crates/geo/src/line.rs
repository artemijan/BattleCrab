//! Ports of `geoengine/util/GridLineIterator2D` and `GridLineIterator3D` —
//! the Bresenham-style cell walkers the geo engine drives its LOS / move
//! checks with.
//!
//! These are **not** `Iterator`s, and the stepping method is deliberately not
//! called `next`. Java's is, but the two contracts differ in a way that would
//! mislead here: `Iterator::next` *returns* the item and ends with `None`,
//! whereas these return `bool` for "did I move?" and leave the caller to read
//! `x()`/`y()`/`z()` afterwards. A method called `next` returning `bool` invites
//! exactly the wrong reading. Hence [`advance`](GridLineIterator2D::advance),
//! the same name on both types.
//!
//! (The struct names keep Java's `…Iterator` spelling because they are the
//! citation — the doc line above is how you find the original.)

/// `util/GridLineIterator2D`: walks geo cells from src to dst in 2D. The first
/// [`advance`](Self::advance) yields the source point itself.
///
/// The error term runs Java's way: it starts at half the dominant delta, the
/// minor delta is *subtracted* each step, and the minor axis steps when it
/// goes negative. The older `LinePointIterator` added and stepped at `>=`,
/// which rounds the other way whenever the dominant delta is even, so the two
/// walk different cells on such lines (and a wall corner can sit on one and
/// not the other).
pub struct GridLineIterator2D {
    cur_x: i32,
    cur_y: i32,
    dst_x: i32,
    dst_y: i32,
    dx: i64,
    dy: i64,
    sx: i32,
    sy: i32,
    steep: bool,
    error: i64,
    first: bool,
}

impl GridLineIterator2D {
    #[must_use]
    pub fn new(src_x: i32, src_y: i32, dst_x: i32, dst_y: i32) -> Self {
        let dx = (i64::from(dst_x) - i64::from(src_x)).abs();
        let dy = (i64::from(dst_y) - i64::from(src_y)).abs();
        let steep = dy > dx;
        Self {
            cur_x: src_x,
            cur_y: src_y,
            dst_x,
            dst_y,
            dx,
            dy,
            // `Integer.compare(end, start)`: -1, 0 or 1.
            sx: dst_x.cmp(&src_x) as i32,
            sy: dst_y.cmp(&src_y) as i32,
            steep,
            error: if steep { dy / 2 } else { dx / 2 },
            first: true,
        }
    }

    /// Step to the next cell along the line, or report that the destination
    /// has been reached. Read the position off `x()`/`y()` after each `true`.
    pub fn advance(&mut self) -> bool {
        if self.first {
            self.first = false;
            return true;
        }
        if self.cur_x == self.dst_x && self.cur_y == self.dst_y {
            return false;
        }
        if self.steep {
            self.cur_y += self.sy;
            self.error -= self.dx;
            if self.error < 0 {
                self.cur_x += self.sx;
                self.error += self.dy;
            }
        } else {
            self.cur_x += self.sx;
            self.error -= self.dy;
            if self.error < 0 {
                self.cur_y += self.sy;
                self.error += self.dx;
            }
        }
        true
    }

    #[must_use]
    pub fn x(&self) -> i32 {
        self.cur_x
    }

    #[must_use]
    pub fn y(&self) -> i32 {
        self.cur_y
    }
}

/// `util/GridLineIterator3D`: 3D variant used by the LOS check; z steps along
/// the "bee line" between the two heights. Consecutive points may share the
/// same x/y (z-major lines) — callers skip those.
pub struct GridLineIterator3D {
    src_x: i32,
    src_y: i32,
    src_z: i32,
    dst_x: i32,
    dst_y: i32,
    dst_z: i32,
    dx: i64,
    dy: i64,
    dz: i64,
    sx: i64,
    sy: i64,
    sz: i64,
    error: i64,
    error2: i64,
    first: bool,
}

impl GridLineIterator3D {
    #[must_use]
    pub fn new(src_x: i32, src_y: i32, src_z: i32, dst_x: i32, dst_y: i32, dst_z: i32) -> Self {
        let dx = (i64::from(dst_x) - i64::from(src_x)).abs();
        let dy = (i64::from(dst_y) - i64::from(src_y)).abs();
        let dz = (i64::from(dst_z) - i64::from(src_z)).abs();
        let error = if dx >= dy && dx >= dz {
            dx / 2
        } else if dy >= dx && dy >= dz {
            dy / 2
        } else {
            dz / 2
        };
        Self {
            src_x,
            src_y,
            src_z,
            dst_x,
            dst_y,
            dst_z,
            dx,
            dy,
            dz,
            sx: if src_x < dst_x { 1 } else { -1 },
            sy: if src_y < dst_y { 1 } else { -1 },
            sz: if src_z < dst_z { 1 } else { -1 },
            error,
            error2: error,
            first: true,
        }
    }

    /// Step to the next cell along the line, or report that the destination
    /// has been reached. Read the position off `x()`/`y()`/`z()` after each
    /// `true`.
    pub fn advance(&mut self) -> bool {
        if self.first {
            self.first = false;
            return true;
        }
        if self.dx >= self.dy && self.dx >= self.dz {
            if self.src_x != self.dst_x {
                self.src_x += self.sx as i32;
                self.error += self.dy;
                if self.error >= self.dx {
                    self.src_y += self.sy as i32;
                    self.error -= self.dx;
                }
                self.error2 += self.dz;
                if self.error2 >= self.dx {
                    self.src_z += self.sz as i32;
                    self.error2 -= self.dx;
                }
                return true;
            }
        } else if self.dy >= self.dx && self.dy >= self.dz {
            if self.src_y != self.dst_y {
                self.src_y += self.sy as i32;
                self.error += self.dx;
                if self.error >= self.dy {
                    self.src_x += self.sx as i32;
                    self.error -= self.dy;
                }
                self.error2 += self.dz;
                if self.error2 >= self.dy {
                    self.src_z += self.sz as i32;
                    self.error2 -= self.dy;
                }
                return true;
            }
        } else if self.src_z != self.dst_z {
            self.src_z += self.sz as i32;
            self.error += self.dx;
            if self.error >= self.dz {
                self.src_x += self.sx as i32;
                self.error -= self.dz;
            }
            self.error2 += self.dy;
            if self.error2 >= self.dz {
                self.src_y += self.sy as i32;
                self.error2 -= self.dz;
            }
            return true;
        }
        false
    }

    #[must_use]
    pub fn x(&self) -> i32 {
        self.src_x
    }

    #[must_use]
    pub fn y(&self) -> i32 {
        self.src_y
    }

    #[must_use]
    pub fn z(&self) -> i32 {
        self.src_z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 2D iterator must start at the source, end exactly on the
    /// destination, and step one cell per `advance()` along the driving axis.
    #[test]
    fn line_2d_walks_from_src_to_dst() {
        let mut it = GridLineIterator2D::new(0, 0, 5, 2);
        let mut points = Vec::new();
        while it.advance() {
            points.push((it.x(), it.y()));
        }
        assert_eq!(points.first(), Some(&(0, 0)));
        assert_eq!(points.last(), Some(&(5, 2)));
        assert_eq!(points.len(), 6, "x-major line yields dx+1 points");
        for w in points.windows(2) {
            assert_eq!((w[1].0 - w[0].0).abs(), 1, "x advances every step");
            assert!((w[1].1 - w[0].1).abs() <= 1);
        }
    }

    /// **Even dominant deltas round Java's way.** `GridLineIterator2D` steps
    /// the minor axis only once the error goes negative, so (0,0)→(2,1)
    /// passes (1,0), where the old add-and-compare walker passed (1,1).
    #[test]
    fn round12_line_2d_rounds_like_grid_line_iterator() {
        let walk = |x1, y1| {
            let mut it = GridLineIterator2D::new(0, 0, x1, y1);
            let mut points = Vec::new();
            while it.advance() {
                points.push((it.x(), it.y()));
            }
            points
        };
        assert_eq!(walk(2, 1), vec![(0, 0), (1, 0), (2, 1)]);
        assert_eq!(walk(1, 2), vec![(0, 0), (0, 1), (1, 2)]);
        assert_eq!(walk(-2, -1), vec![(0, 0), (-1, 0), (-2, -1)]);
        // A pure diagonal still steps both axes every time.
        assert_eq!(walk(2, 2), vec![(0, 0), (1, 1), (2, 2)]);
    }

    /// Degenerate line: a single point, yielded exactly once.
    #[test]
    fn line_2d_single_point() {
        let mut it = GridLineIterator2D::new(3, 4, 3, 4);
        assert!(it.advance());
        assert_eq!((it.x(), it.y()), (3, 4));
        assert!(!it.advance());
    }

    /// The 3D iterator interpolates z monotonically between the endpoints and
    /// lands exactly on the destination.
    #[test]
    fn line_3d_interpolates_z() {
        let mut it = GridLineIterator3D::new(0, 0, 0, 10, 0, 5);
        let mut points = Vec::new();
        while it.advance() {
            points.push((it.x(), it.y(), it.z()));
        }
        assert_eq!(points.first(), Some(&(0, 0, 0)));
        assert_eq!(points.last(), Some(&(10, 0, 5)));
        for w in points.windows(2) {
            assert!(w[1].2 >= w[0].2, "z never steps backwards on a rising line");
        }
    }
}
