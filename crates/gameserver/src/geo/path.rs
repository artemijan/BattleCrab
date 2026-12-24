//! Port of `geoengine/pathfinding` (`PathFinding` + `NodeBuffer`/`GeoNode`/
//! `GeoLocation`) — an A* search over geo cells (g = summed step weights,
//! h = distance to the target, the open list a binary heap ordered by f then
//! h) and the LOS postfilter, as a pure function over `&GeoEngine`. Java's
//! cross-thread buffer pool (`PathFindBuffers`, locking, temp-buffer
//! overflow) is collapsed to "pick the smallest configured buffer size that
//! fits, allocate fresh" — the search runs on the single path-worker thread
//! (`geo::worker`), so pooling buys nothing; only the size ceiling (a too-far
//! request finds no buffer and fails, same as Java) is preserved.
//!
//! The open list reproduces `java.util.PriorityQueue`'s array heap step for
//! step (`offer`/`poll`/`remove` with its `siftUp`/`siftDown`), because nodes
//! of equal f and h are common on a grid and the heap layout decides which of
//! them is expanded first — and so which of several equally short routes is
//! returned. Unlike Java it keeps each node's heap slot, so `contains` and
//! `remove` are O(1) and O(log n) where Java scans the array.

use super::{GeoEngine, GeoView};
use super::{NSWE_EAST, NSWE_NORTH, NSWE_SOUTH, NSWE_WEST};

/// `NodeBuffer.MAX_ITERATIONS`.
const MAX_ITERATIONS: usize = 7000;

/// The pathfinding tuning block of `GeoEngine.ini` (`Config.java` geoengine
/// section). Defaults match Java's.
#[derive(Debug, Clone)]
pub struct PathConfig {
    /// Buffer map sizes parsed from `PathFindBuffers` (counts dropped —
    /// see the module note), ascending.
    pub buffer_sizes: Vec<i32>,
    /// `LowWeight`: cost bias of a plain cardinal step.
    pub low_weight: f64,
    /// `MediumWeight`: step next to an obstacle.
    pub medium_weight: f64,
    /// `HighWeight`: step onto a constrained cell (missing exits / z jump).
    pub high_weight: f64,
    /// `AdvancedDiagonalStrategy`: expand diagonal neighbours too.
    pub advanced_diagonal_strategy: bool,
    /// `DiagonalWeight`: cost bias of a diagonal step.
    pub diagonal_weight: f64,
    /// `MaxPostfilterPasses`: 0 disables the LOS postfilter.
    pub max_postfilter_passes: i32,
}

impl Default for PathConfig {
    fn default() -> Self {
        Self {
            buffer_sizes: parse_buffer_sizes("100x6;128x6;192x6;256x4;320x4;384x4;500x2"),
            low_weight: 0.5,
            medium_weight: 2.0,
            high_weight: 3.0,
            advanced_diagonal_strategy: true,
            // `GeoEngineConfig` reads the weights as `float`s.
            diagonal_weight: 0.707f32 as f64,
            max_postfilter_passes: 3,
        }
    }
}

/// Parse the `PathFindBuffers` value ("100x6;128x6;…") into the map sizes,
/// in file order: Java's `alloc` takes the first size that fits, so a
/// misordered list picks a larger buffer than needed there too.
///
/// A malformed entry (not exactly `size x count` after Java's `split`, or a
/// number `Integer.parseInt` refuses) makes Java's `PathFinding` constructor
/// throw `Error("CellPathFinding: load aborted")`, and every path search
/// after it fails; the port logs it and keeps no buffer, so every search
/// finds no path.
pub fn parse_buffer_sizes(spec: &str) -> Vec<i32> {
    /// Java `String.split` with no limit: trailing empty pieces are dropped.
    fn java_split(s: &str, sep: char) -> Vec<&str> {
        let mut parts: Vec<&str> = s.split(sep).collect();
        while parts.len() > 1 && parts.last() == Some(&"") {
            parts.pop();
        }
        if parts == [""] && !s.is_empty() {
            parts.clear();
        }
        parts
    }
    let mut sizes = Vec::new();
    for buffer in java_split(spec, ';') {
        let args = java_split(buffer, 'x');
        let parsed = match args.as_slice() {
            [size, count] => size.parse::<i32>().ok().zip(count.parse::<i32>().ok()),
            _ => None,
        };
        let Some((size, _count)) = parsed else {
            tracing::warn!(
                "CellPathFinding: Problem during buffer init: Invalid buffer definition: {buffer}"
            );
            return Vec::new();
        };
        sizes.push(size);
    }
    sizes
}

/// `GeoLocation`: a geo cell with its per-direction passability and nearest
/// height captured at node-creation z.
#[derive(Debug, Clone, Copy)]
struct NodeLoc {
    geo_x: i32,
    geo_y: i32,
    nswe: u8,
    geo_height: i32,
}

impl NodeLoc {
    fn new(geo: &GeoEngine, x: i32, y: i32, z: i32) -> Self {
        let mut nswe = 0u8;
        for dir in [NSWE_NORTH, NSWE_EAST, NSWE_SOUTH, NSWE_WEST] {
            if geo.check_nearest_nswe(x, y, z, dir) {
                nswe |= dir;
            }
        }
        Self {
            geo_x: x,
            geo_y: y,
            nswe,
            geo_height: geo.get_nearest_z(x, y, z),
        }
    }

    fn can_go(&self, dir: u8) -> bool {
        (self.nswe & dir) != 0
    }

    fn can_go_none(&self) -> bool {
        self.nswe == 0
    }

    fn can_go_all(&self) -> bool {
        self.nswe == (NSWE_NORTH | NSWE_EAST | NSWE_SOUTH | NSWE_WEST)
    }
}

/// `GeoNode`, arena-allocated: `parent` is an index into
/// `NodeBuffer.nodes` (-1 = none) instead of object references.
#[derive(Debug, Clone, Copy)]
struct GeoNode {
    loc: NodeLoc,
    parent: i32,
    /// Actual cost from the start; -1 until first weighed (`resetCosts`).
    g: f64,
    /// Heuristic: distance to the target.
    h: f64,
    f: f64,
    /// In `_closedList`.
    closed: bool,
    /// Slot in the open-list heap, -1 when not in it (`_openList.contains`).
    heap_pos: i32,
}

/// `NodeBuffer`: a `map_size`² window of cells centred on the from→to
/// midpoint, holding the search state for one `find_path` call.
struct NodeBuffer<'a> {
    geo: &'a GeoEngine,
    cfg: &'a PathConfig,
    map_size: i32,
    /// (ax * map_size + ay) → node index + 1; 0 = no node yet.
    grid: Vec<u32>,
    nodes: Vec<GeoNode>,
    base_x: i32,
    base_y: i32,
    target_x: i32,
    target_y: i32,
    target_z: i32,
    current: usize,
    /// `_openList`: node indices in `java.util.PriorityQueue` array order.
    open: Vec<usize>,
}

impl<'a> NodeBuffer<'a> {
    fn new(geo: &'a GeoEngine, cfg: &'a PathConfig, map_size: i32) -> Self {
        Self {
            geo,
            cfg,
            map_size,
            grid: vec![0; (map_size * map_size) as usize],
            nodes: Vec::new(),
            base_x: 0,
            base_y: 0,
            target_x: 0,
            target_y: 0,
            target_z: 0,
            current: 0,
            open: Vec::new(),
        }
    }

    /// `NodeBuffer.findPath` — returns the arena index of the target node.
    fn find_path(&mut self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> Option<usize> {
        // Middle of the line (x,y)-(tx,ty) lands in the center of the buffer.
        self.base_x = x + ((tx - x - self.map_size) / 2);
        self.base_y = y + ((ty - y - self.map_size) / 2);
        self.target_x = tx;
        self.target_y = ty;
        self.target_z = tz;
        self.current = self.get_node(x, y, z)?;
        let h = self.cost(x, y, z);
        let start = &mut self.nodes[self.current];
        start.g = 0.0;
        start.h = h;
        start.f = h;
        self.offer(self.current);

        for _ in 0..MAX_ITERATIONS {
            self.current = self.poll()?; // Empty open list: no path.
            let loc = self.nodes[self.current].loc;
            if loc.geo_x == self.target_x
                && loc.geo_y == self.target_y
                && (loc.geo_height - self.target_z).abs() < 64
            {
                return Some(self.current); // Found.
            }
            self.nodes[self.current].closed = true;
            self.get_neighbors();
        }
        None
    }

    /// `NodeBuffer.getNeighbors`.
    fn get_neighbors(&mut self) {
        let loc = self.nodes[self.current].loc;
        if loc.can_go_none() {
            return;
        }
        let (x, y, z) = (loc.geo_x, loc.geo_y, loc.geo_height);

        let node_e = if loc.can_go(NSWE_EAST) {
            self.add_node(x + 1, y, z, false)
        } else {
            None
        };
        let node_s = if loc.can_go(NSWE_SOUTH) {
            self.add_node(x, y + 1, z, false)
        } else {
            None
        };
        let node_w = if loc.can_go(NSWE_WEST) {
            self.add_node(x - 1, y, z, false)
        } else {
            None
        };
        let node_n = if loc.can_go(NSWE_NORTH) {
            self.add_node(x, y - 1, z, false)
        } else {
            None
        };

        if !self.cfg.advanced_diagonal_strategy {
            return;
        }
        // The cardinal nodes' exits are fixed at node creation, so a snapshot
        // lets the diagonal inserts below borrow `self` mutably.
        let loc_of = |n: Option<usize>| n.map(|i| self.nodes[i].loc);
        let (node_e, node_s, node_w, node_n) = (
            loc_of(node_e),
            loc_of(node_s),
            loc_of(node_w),
            loc_of(node_n),
        );
        let can = |n: Option<NodeLoc>, dir: u8| n.is_some_and(|loc| loc.can_go(dir));

        if can(node_e, NSWE_SOUTH) && can(node_s, NSWE_EAST) {
            self.add_node(x + 1, y + 1, z, true);
        }
        if can(node_w, NSWE_SOUTH) && can(node_s, NSWE_WEST) {
            self.add_node(x - 1, y + 1, z, true);
        }
        if can(node_e, NSWE_NORTH) && can(node_n, NSWE_EAST) {
            self.add_node(x + 1, y - 1, z, true);
        }
        if can(node_w, NSWE_NORTH) && can(node_n, NSWE_WEST) {
            self.add_node(x - 1, y - 1, z, true);
        }
    }

    /// `NodeBuffer.getNode`: cell → arena node, created on first visit.
    /// Nodes are keyed by (x, y) only — a revisit at a different z reuses the
    /// existing node, same as Java.
    fn get_node(&mut self, x: i32, y: i32, z: i32) -> Option<usize> {
        let ax = x - self.base_x;
        if ax < 0 || ax >= self.map_size {
            return None;
        }
        let ay = y - self.base_y;
        if ay < 0 || ay >= self.map_size {
            return None;
        }
        let slot = (ax * self.map_size + ay) as usize;
        match self.grid[slot] {
            0 => {
                let idx = self.nodes.len();
                self.nodes.push(GeoNode {
                    loc: NodeLoc::new(self.geo, x, y, z),
                    parent: -1,
                    g: -1.0,
                    h: 0.0,
                    f: 0.0,
                    closed: false,
                    heap_pos: -1,
                });
                self.grid[slot] = (idx + 1) as u32;
                Some(idx)
            }
            n => Some((n - 1) as usize),
        }
    }

    /// `NodeBuffer.addNode`: weigh the step onto a neighbour and open it, or
    /// re-parent it when this route reaches it cheaper. Closed nodes are left
    /// alone.
    fn add_node(&mut self, x: i32, y: i32, z: i32, diagonal: bool) -> Option<usize> {
        let new_idx = self.get_node(x, y, z)?;
        if self.nodes[new_idx].closed {
            return Some(new_idx);
        }

        let geo_z = self.nodes[new_idx].loc.geo_height;
        let step_z = (geo_z - self.nodes[self.current].loc.geo_height).abs();
        let mut weight = if diagonal {
            self.cfg.diagonal_weight
        } else {
            self.cfg.low_weight
        };
        if !self.nodes[new_idx].loc.can_go_all() || step_z > 16 {
            weight = self.cfg.high_weight;
        } else if self.is_high_weight(x + 1, y, geo_z)
            || self.is_high_weight(x - 1, y, geo_z)
            || self.is_high_weight(x, y + 1, geo_z)
            || self.is_high_weight(x, y - 1, geo_z)
        {
            weight = self.cfg.medium_weight;
        }

        let new_g = self.nodes[self.current].g + weight;
        let in_open = self.nodes[new_idx].heap_pos >= 0;
        if !in_open || new_g < self.nodes[new_idx].g {
            let h = self.cost(x, y, geo_z);
            let node = &mut self.nodes[new_idx];
            node.parent = self.current as i32;
            node.g = new_g;
            node.h = h;
            node.f = new_g + h;
            if in_open {
                // "Update position in priority queue."
                self.remove(new_idx);
            }
            self.offer(new_idx);
        }
        Some(new_idx)
    }

    /// `NodeBuffer.isHighWeight` — is the cell beside a neighbour off the
    /// buffer, impassable, or a step of more than 16 from `z`?
    ///
    /// `&mut self` despite the `is_` name, and deliberately so: [`get_node`]
    /// *creates* the node on first touch, and for the cells one ring out from
    /// the frontier this probe is usually what touches them first. Nodes are
    /// keyed by (x, y) alone, while their `nswe` and `geo_height` are resolved
    /// from whatever `z` created them ([`NodeLoc::new`]) — so a version of this
    /// that peeked without inserting would leave those cells to be created
    /// later, from a different `z`, and the search would see different heights
    /// and exits there. Java allocates here too; the side effect is part of the
    /// algorithm, not a wart to be borrowed away.
    ///
    /// [`get_node`]: Self::get_node
    fn is_high_weight(&mut self, x: i32, y: i32, z: i32) -> bool {
        match self.get_node(x, y, z) {
            None => true,
            Some(idx) => {
                let loc = self.nodes[idx].loc;
                !loc.can_go_all() || (loc.geo_height - z).abs() > 16
            }
        }
    }

    /// `NodeBuffer.getCost` — the 3D distance to the target, z scaled down by
    /// 16 (cells are 16 units wide).
    fn cost(&self, x: i32, y: i32, z: i32) -> f64 {
        let dx = (x - self.target_x) as f64;
        let dy = (y - self.target_y) as f64;
        let dz = (z - self.target_z) as f64;
        (dx * dx + dy * dy + (dz * dz) / 256.0).sqrt()
    }

    // --- `_openList`, a `java.util.PriorityQueue` ---

    /// The queue's comparator: f, then h (`Double.compare`).
    fn cmp(&self, a: usize, b: usize) -> std::cmp::Ordering {
        let (a, b) = (&self.nodes[a], &self.nodes[b]);
        a.f.total_cmp(&b.f).then(a.h.total_cmp(&b.h))
    }

    fn place(&mut self, k: usize, node: usize) {
        self.open[k] = node;
        self.nodes[node].heap_pos = k as i32;
    }

    /// `PriorityQueue.offer`.
    fn offer(&mut self, node: usize) {
        let k = self.open.len();
        self.open.push(node);
        self.sift_up(k, node);
    }

    /// `PriorityQueue.poll`.
    fn poll(&mut self) -> Option<usize> {
        let result = *self.open.first()?;
        let last = self.open.pop()?;
        if !self.open.is_empty() {
            self.sift_down(0, last);
        }
        self.nodes[result].heap_pos = -1;
        Some(result)
    }

    /// `PriorityQueue.remove(o)` → `removeAt(indexOf(o))`.
    fn remove(&mut self, node: usize) {
        let i = self.nodes[node].heap_pos as usize;
        self.nodes[node].heap_pos = -1;
        let moved = self.open.pop().expect("node is in the open list");
        if i < self.open.len() {
            self.sift_down(i, moved);
            if self.open[i] == moved {
                self.sift_up(i, moved);
            }
        }
    }

    /// `PriorityQueue.siftUpUsingComparator`.
    fn sift_up(&mut self, mut k: usize, node: usize) {
        while k > 0 {
            let parent = (k - 1) >> 1;
            let e = self.open[parent];
            if self.cmp(node, e).is_ge() {
                break;
            }
            self.place(k, e);
            k = parent;
        }
        self.place(k, node);
    }

    /// `PriorityQueue.siftDownUsingComparator`.
    fn sift_down(&mut self, mut k: usize, node: usize) {
        let n = self.open.len();
        let half = n >> 1;
        while k < half {
            let mut child = (k << 1) + 1;
            let right = child + 1;
            if right < n && self.cmp(self.open[child], self.open[right]).is_gt() {
                child = right;
            }
            let c = self.open[child];
            if self.cmp(node, c).is_le() {
                break;
            }
            self.place(k, c);
            k = child;
        }
        self.place(k, node);
    }

    /// `PathFinding.constructPath`: walk the parent chain from the target
    /// back to the start, keeping only the points where the moving direction
    /// changes, in start→target order as (geo_x, geo_y, geo_height).
    fn construct_path(&self, target: usize) -> Vec<(i32, i32, i32)> {
        let mut path = Vec::new();
        let mut previous_direction = (i32::MIN, i32::MIN);
        let mut temp = target;
        while self.nodes[temp].parent != -1 {
            let parent = self.nodes[temp].parent as usize;
            // The step away from the parent — and, under the plain strategy,
            // the step away from the *grandparent* instead when those two hops
            // form one clean diagonal, which is how Java collapses a staircase
            // into a single route point.
            let mut direction = (
                self.nodes[temp].loc.geo_x - self.nodes[parent].loc.geo_x,
                self.nodes[temp].loc.geo_y - self.nodes[parent].loc.geo_y,
            );
            if !self.cfg.advanced_diagonal_strategy && self.nodes[parent].parent != -1 {
                let grandparent = self.nodes[parent].parent as usize;
                let tmp_x = self.nodes[temp].loc.geo_x - self.nodes[grandparent].loc.geo_x;
                let tmp_y = self.nodes[temp].loc.geo_y - self.nodes[grandparent].loc.geo_y;
                if tmp_x.abs() == tmp_y.abs() {
                    direction = (tmp_x, tmp_y);
                }
            }

            // Only add a new route point if the moving direction changes.
            if direction != previous_direction {
                previous_direction = direction;
                let loc = self.nodes[temp].loc;
                path.push((loc.geo_x, loc.geo_y, loc.geo_height));
            }

            temp = parent;
        }
        path.reverse();
        path
    }
}

/// `PathFinding.findPath`: the full search — buffer sizing, cell search,
/// path construction, LOS postfilter — returning route points in world
/// coordinates (`NodeLoc.getX()/getY()/getZ()`), or `None` when either end
/// has no geodata, the target is farther than the largest buffer, or the
/// search exhausts. `geo` is the view of the mover's instance;
/// `playable` keeps its Java meaning (players get multiple postfilter
/// passes, AI gets one).
pub fn find_path(
    geo: GeoView<'_>,
    cfg: &PathConfig,
    (x, y, z): (i32, i32, i32),
    (tx, ty, tz): (i32, i32, i32),
    playable: bool,
) -> Option<Vec<(i32, i32, i32)>> {
    let gx = geo.get_geo_x(x);
    let gy = geo.get_geo_y(y);
    if !geo.has_geo(x, y) {
        return None;
    }
    let gz = geo.get_height(x, y, z);
    let gtx = geo.get_geo_x(tx);
    let gty = geo.get_geo_y(ty);
    if !geo.has_geo(tx, ty) {
        return None;
    }
    let gtz = geo.get_height(tx, ty, tz);

    // Java `alloc`: smallest configured buffer that fits, none ⇒ no path.
    let size = 64 + 2 * (gx - gtx).abs().max((gy - gty).abs());
    let map_size = cfg.buffer_sizes.iter().copied().find(|&s| s >= size)?;

    let mut buffer = NodeBuffer::new(&geo, cfg, map_size);
    let result = buffer.find_path(gx, gy, gz, gtx, gty, gtz)?;
    let mut path: Vec<(i32, i32, i32)> = buffer
        .construct_path(result)
        .into_iter()
        .map(|(nx, ny, nz)| (geo.get_world_x(nx), geo.get_world_y(ny), nz))
        .collect();

    if path.len() < 3 || cfg.max_postfilter_passes <= 0 {
        return Some(path);
    }

    // LOS postfilter: drop every middle point the mover could skip by
    // walking straight to the point after it. AI gets a single pass.
    let mut pass = 0;
    loop {
        pass += 1;
        let mut removed = false;
        let (mut cur_x, mut cur_y, mut cur_z) = (x, y, z);
        let mut i = 0;
        while i + 1 < path.len() {
            let (end_x, end_y, end_z) = path[i + 1];
            if geo.can_move_to_target(cur_x, cur_y, cur_z, end_x, end_y, end_z) {
                path.remove(i);
                removed = true;
            } else {
                (cur_x, cur_y, cur_z) = path[i];
                i += 1;
            }
        }
        if !(playable && removed && path.len() > 2 && pass < cfg.max_postfilter_passes) {
            break;
        }
    }

    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::region::{REGION_CELLS_X, REGION_CELLS_Y};
    use crate::geo::{synthetic_region, wall_column, wall_column_with_gap};

    const BASE_GEO_X: i32 = 11 * REGION_CELLS_X;
    const BASE_GEO_Y: i32 = 10 * REGION_CELLS_Y;

    /// Flat ground with a north-south wall at local cell x == 10, open only
    /// at local y ∈ [1000, 1004) — the classic walk-around case. The scene
    /// sits ~1000 cells from the region edges so the search cannot skirt the
    /// wall through unloaded void (see [`wall_column_with_gap`]).
    fn walled_engine() -> GeoEngine {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(wall_column_with_gap(1000..1004)));
        engine
    }

    fn world_at(g: &GeoEngine, cx: i32, cy: i32) -> (i32, i32) {
        (
            g.get_world_x(BASE_GEO_X + cx),
            g.get_world_y(BASE_GEO_Y + cy),
        )
    }

    #[test]
    fn path_walks_around_wall_through_gap() {
        let g = walled_engine();
        let cfg = PathConfig::default();
        let (x0, y0) = world_at(&g, 5, 995);
        let (x1, y1) = world_at(&g, 15, 995);
        // Sanity: the straight line is blocked.
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));

        let path =
            find_path(g.within(0), &cfg, (x0, y0, 0), (x1, y1, 0), true).expect("path via the gap");
        assert!(!path.is_empty());
        // The route must dip south into the gap rows.
        let gap_y = g.get_world_y(BASE_GEO_Y + 1000);
        assert!(
            path.iter().any(|&(_, py, _)| py >= gap_y),
            "path {path:?} should pass through the gap at y >= {gap_y}"
        );
        // Every consecutive leg of the postfiltered path is walkable.
        let (mut cx, mut cy, mut cz) = (x0, y0, 0);
        for &(px, py, pz) in &path {
            assert!(
                g.can_move_to_target(cx, cy, cz, px, py, pz),
                "leg ({cx},{cy}) -> ({px},{py}) not walkable in {path:?}"
            );
            (cx, cy, cz) = (px, py, pz);
        }
        // And the last point is the destination cell.
        let (lx, ly, _) = *path.last().unwrap();
        assert_eq!((lx, ly), (x1, y1));
    }

    /// **The open list is `java.util.PriorityQueue`'s heap.** Polls come out
    /// by f, then h, and a node re-weighed while open (Java's `remove` +
    /// `add`) moves to its new place; every polled node leaves the heap.
    #[test]
    fn round12_open_list_orders_by_f_then_h() {
        fn open(buf: &mut NodeBuffer<'_>, x: i32, f: f64, h: f64) -> usize {
            let i = buf.get_node(x, 0, 0).expect("inside the buffer");
            buf.nodes[i].f = f;
            buf.nodes[i].h = h;
            buf.offer(i);
            i
        }
        let g = GeoEngine::empty();
        let cfg = PathConfig::default();
        let mut buf = NodeBuffer::new(&g, &cfg, 16);
        let a = open(&mut buf, 0, 5.0, 1.0);
        let b = open(&mut buf, 1, 3.0, 2.0);
        let c = open(&mut buf, 2, 3.0, 1.0);
        let d = open(&mut buf, 3, 4.0, 0.0);
        buf.nodes[d].f = 1.0;
        buf.remove(d);
        buf.offer(d);
        let order: Vec<usize> = std::iter::from_fn(|| buf.poll()).collect();
        assert_eq!(order, vec![d, c, b, a]);
        assert!(buf.nodes.iter().all(|n| n.heap_pos == -1));
    }

    #[test]
    fn sealed_wall_yields_no_path() {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(wall_column));
        let cfg = PathConfig::default();
        let (x0, y0) = world_at(&engine, 5, 1000);
        let (x1, y1) = world_at(&engine, 15, 1000);
        assert_eq!(
            find_path(engine.within(0), &cfg, (x0, y0, 0), (x1, y1, 0), true),
            None
        );
    }

    #[test]
    fn no_geodata_yields_no_path() {
        let g = GeoEngine::empty();
        let cfg = PathConfig::default();
        assert_eq!(
            find_path(g.within(0), &cfg, (0, 0, 0), (1000, 0, 0), true),
            None
        );
    }

    #[test]
    fn too_far_for_any_buffer_yields_no_path() {
        let g = walled_engine();
        let cfg = PathConfig::default();
        let (x0, y0) = world_at(&g, 5, 995);
        // Largest default buffer is 500 cells: (500 - 64) / 2 = 218 cells
        // ≈ 3488 world units; ask for well past that inside the region.
        let (x1, y1) = world_at(&g, 5 + 300, 995);
        assert_eq!(
            find_path(g.within(0), &cfg, (x0, y0, 0), (x1, y1, 0), true),
            None
        );
    }
}
