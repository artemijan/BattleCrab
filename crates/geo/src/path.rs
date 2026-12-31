use super::{GeoEngine, GeoView};
use super::{NSWE_EAST, NSWE_NORTH, NSWE_SOUTH, NSWE_WEST};
use commons::number::ToNumber;
use data::config::geoengine::PathConfig;

const MAX_ITERATIONS: usize = 7000;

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

#[derive(Debug, Clone, Copy)]
struct GeoNode {
    loc: NodeLoc,
    parent: i32,
    g: f64,
    h: f64,
    f: f64,
    closed: bool,
    heap_pos: i32,
}

struct NodeBuffer<'a> {
    geo: &'a GeoEngine,
    cfg: &'a PathConfig,
    map_size: i32,
    grid: Vec<u32>,
    nodes: Vec<GeoNode>,
    base_x: i32,
    base_y: i32,
    target_x: i32,
    target_y: i32,
    target_z: i32,
    current: usize,
    /// A hand-written binary heap: its layout breaks ties between equal nodes
    /// and so decides which of several equally short routes is returned.
    open: Vec<usize>,
}

impl<'a> NodeBuffer<'a> {
    fn new(geo: &'a GeoEngine, cfg: &'a PathConfig, map_size: i32) -> Self {
        Self {
            geo,
            cfg,
            map_size,
            grid: vec![0; (map_size * map_size).cast_unsigned() as usize],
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

    fn find_path(&mut self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> Option<usize> {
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
            self.current = self.poll()?;
            let loc = self.nodes[self.current].loc;
            if loc.geo_x == self.target_x
                && loc.geo_y == self.target_y
                && (loc.geo_height - self.target_z).abs() < 64
            {
                return Some(self.current);
            }
            self.nodes[self.current].closed = true;
            self.get_neighbors();
        }
        None
    }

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

    /// Nodes are keyed by (x, y) only: a revisit at another z reuses the node.
    fn get_node(&mut self, x: i32, y: i32, z: i32) -> Option<usize> {
        let ax = x - self.base_x;
        if ax < 0 || ax >= self.map_size {
            return None;
        }
        let ay = y - self.base_y;
        if ay < 0 || ay >= self.map_size {
            return None;
        }
        let slot = (ax * self.map_size + ay).cast_unsigned() as usize;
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
                self.grid[slot] = (idx + 1).to_u32();
                Some(idx)
            }
            n => Some((n - 1) as usize),
        }
    }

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
            node.parent = self.current.to_i32();
            node.g = new_g;
            node.h = h;
            node.f = new_g + h;
            if in_open {
                self.remove(new_idx);
            }
            self.offer(new_idx);
        }
        Some(new_idx)
    }

    /// `&mut self` on purpose: probing creates the node, whose exits and height
    /// come from the `z` that created it, so peeking without inserting would
    /// change the search.
    fn is_high_weight(&mut self, x: i32, y: i32, z: i32) -> bool {
        match self.get_node(x, y, z) {
            None => true,
            Some(idx) => {
                let loc = self.nodes[idx].loc;
                !loc.can_go_all() || (loc.geo_height - z).abs() > 16
            }
        }
    }

    fn cost(&self, x: i32, y: i32, z: i32) -> f64 {
        let dx = f64::from(x - self.target_x);
        let dy = f64::from(y - self.target_y);
        let dz = f64::from(z - self.target_z);
        (dx * dx + dy * dy + (dz * dz) / 256.0).sqrt()
    }

    fn cmp(&self, a: usize, b: usize) -> std::cmp::Ordering {
        let (a, b) = (&self.nodes[a], &self.nodes[b]);
        a.f.total_cmp(&b.f).then(a.h.total_cmp(&b.h))
    }

    fn place(&mut self, k: usize, node: usize) {
        self.open[k] = node;
        self.nodes[node].heap_pos = k.to_i32();
    }

    fn offer(&mut self, node: usize) {
        let k = self.open.len();
        self.open.push(node);
        self.sift_up(k, node);
    }

    fn poll(&mut self) -> Option<usize> {
        let result = *self.open.first()?;
        let last = self.open.pop()?;
        if !self.open.is_empty() {
            self.sift_down(0, last);
        }
        self.nodes[result].heap_pos = -1;
        Some(result)
    }

    fn remove(&mut self, node: usize) {
        let i = self.nodes[node].heap_pos.cast_unsigned() as usize;
        self.nodes[node].heap_pos = -1;
        let moved = self.open.pop().expect("node is in the open list");
        if i < self.open.len() {
            self.sift_down(i, moved);
            if self.open[i] == moved {
                self.sift_up(i, moved);
            }
        }
    }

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

    fn construct_path(&self, target: usize) -> Vec<(i32, i32, i32)> {
        let mut path = Vec::new();
        let mut previous_direction = (i32::MIN, i32::MIN);
        let mut temp = target;
        while self.nodes[temp].parent != -1 {
            let parent = self.nodes[temp].parent.cast_unsigned() as usize;
            // When the last two hops form a clean diagonal the direction is
            // taken from the grandparent, which collapses a staircase into one
            // route point.
            let mut direction = (
                self.nodes[temp].loc.geo_x - self.nodes[parent].loc.geo_x,
                self.nodes[temp].loc.geo_y - self.nodes[parent].loc.geo_y,
            );
            if !self.cfg.advanced_diagonal_strategy && self.nodes[parent].parent != -1 {
                let grandparent = self.nodes[parent].parent.cast_unsigned() as usize;
                let tmp_x = self.nodes[temp].loc.geo_x - self.nodes[grandparent].loc.geo_x;
                let tmp_y = self.nodes[temp].loc.geo_y - self.nodes[grandparent].loc.geo_y;
                if tmp_x.abs() == tmp_y.abs() {
                    direction = (tmp_x, tmp_y);
                }
            }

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

fn cell_with_geo(geo: &GeoEngine, (x, y, z): (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    if !geo.has_geo(x, y) {
        return None;
    }
    Some((geo.get_geo_x(x), geo.get_geo_y(y), geo.get_height(x, y, z)))
}

#[must_use]
pub fn find_path(
    geo: GeoView<'_>,
    cfg: &PathConfig,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    playable: bool,
) -> Option<Vec<(i32, i32, i32)>> {
    let (gx, gy, gz) = cell_with_geo(&geo, from)?;
    let (gtx, gty, gtz) = cell_with_geo(&geo, to)?;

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

    let mut pass = 0;
    loop {
        pass += 1;
        let mut removed = false;
        let (mut cur_x, mut cur_y, mut cur_z) = from;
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
    use crate::tests::{BASE_GEO_Y, world};
    use crate::{synthetic_region, wall_column, wall_column_with_gap};

    fn walled_engine() -> GeoEngine {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(wall_column_with_gap(1000..1004)));
        engine
    }

    #[test]
    fn path_walks_around_wall_through_gap() {
        let g = walled_engine();
        let cfg = PathConfig::default();
        let (x0, y0) = world(&g, 5, 995);
        let (x1, y1) = world(&g, 15, 995);
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));

        let path =
            find_path(g.within(0), &cfg, (x0, y0, 0), (x1, y1, 0), true).expect("path via the gap");
        assert_ne!(path, [] as [(i32, i32, i32); 0]);
        let gap_y = g.get_world_y(BASE_GEO_Y + 1000);
        assert!(
            path.iter().any(|&(_, py, _)| py >= gap_y),
            "path {path:?} should pass through the gap at y >= {gap_y}"
        );
        let (mut cx, mut cy, mut cz) = (x0, y0, 0);
        for &(px, py, pz) in &path {
            assert!(
                g.can_move_to_target(cx, cy, cz, px, py, pz),
                "leg ({cx},{cy}) -> ({px},{py}) not walkable in {path:?}"
            );
            (cx, cy, cz) = (px, py, pz);
        }
        let (lx, ly, _) = *path.last().unwrap();
        assert_eq!((lx, ly), (x1, y1));
    }

    #[test]
    fn round12_open_list_orders_by_f_then_h() {
        fn open(buf: &mut NodeBuffer<'_>, x: i32, f: f64, h: f64) -> usize {
            let i = buf.get_node(x, 0, 0).expect("inside the buffer");
            buf.nodes[i].f = f;
            buf.nodes[i].h = h;
            buf.offer(i);
            i
        }
        let geo = GeoEngine::empty();
        let cfg = PathConfig::default();
        let mut buf = NodeBuffer::new(&geo, &cfg, 16);
        let last = open(&mut buf, 0, 5.0, 1.0);
        let third = open(&mut buf, 1, 3.0, 2.0);
        let second = open(&mut buf, 2, 3.0, 1.0);
        let first = open(&mut buf, 3, 4.0, 0.0);
        buf.nodes[first].f = 1.0;
        buf.remove(first);
        buf.offer(first);
        let order: Vec<usize> = std::iter::from_fn(|| buf.poll()).collect();
        assert_eq!(order, vec![first, second, third, last]);
        assert!(buf.nodes.iter().all(|n| n.heap_pos == -1));
    }

    #[test]
    fn sealed_wall_yields_no_path() {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(wall_column));
        let cfg = PathConfig::default();
        let (x0, y0) = world(&engine, 5, 1000);
        let (x1, y1) = world(&engine, 15, 1000);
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
        let (x0, y0) = world(&g, 5, 995);
        // Largest default buffer is 500 cells: (500 - 64) / 2 = 218 cells
        // ≈ 3488 world units; ask for well past that inside the region.
        let (x1, y1) = world(&g, 5 + 300, 995);
        assert_eq!(
            find_path(g.within(0), &cfg, (x0, y0, 0), (x1, y1, 0), true),
            None
        );
    }
}
