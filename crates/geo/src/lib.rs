pub mod doors;
pub mod fences;
pub mod line;
pub mod path;
pub mod region;
pub mod worker;

use crate::fences::FenceGrid;
use std::path::Path;

use line::{GridLineIterator2D, GridLineIterator3D};
use region::{REGION_CELLS_X, REGION_CELLS_Y, Region};
use tracing::{info, warn};

use data::model::region::{TILE_X_MAX, TILE_X_MIN, TILE_Y_MAX, TILE_Y_MIN};

pub const NSWE_EAST: u8 = 1 << 0;
pub const NSWE_WEST: u8 = 1 << 1;
pub const NSWE_SOUTH: u8 = 1 << 2;
pub const NSWE_NORTH: u8 = 1 << 3;
pub const NSWE_NORTH_EAST: u8 = NSWE_NORTH | NSWE_EAST;
pub const NSWE_NORTH_WEST: u8 = NSWE_NORTH | NSWE_WEST;
pub const NSWE_SOUTH_EAST: u8 = NSWE_SOUTH | NSWE_EAST;
pub const NSWE_SOUTH_WEST: u8 = NSWE_SOUTH | NSWE_WEST;
pub const NSWE_ALL: u8 = NSWE_EAST | NSWE_WEST | NSWE_SOUTH | NSWE_NORTH;

/// The geo grid is anchored at map tile (0,0), not at the world's minimum X/Y:
/// a region file `x_y` is `geoX / REGION_CELLS_X`.
pub const WORLD_MIN_X: i32 = -655_360;
pub const WORLD_MIN_Y: i32 = -589_824;

const GEO_REGIONS_X: i32 = 32;
const GEO_REGIONS_Y: i32 = 32;
const GEO_REGIONS: usize = (GEO_REGIONS_X * GEO_REGIONS_Y) as usize;

/// A tile below 0 gives an index past the end.
fn tile_slot(tile_x: i32, tile_y: i32) -> usize {
    (tile_x * GEO_REGIONS_Y + tile_y).cast_unsigned() as usize
}

const ELEVATED_SEE_OVER_DISTANCE: i32 = 2;
const MAX_SEE_OVER_HEIGHT: i32 = 48;
const SPAWN_Z_DELTA_LIMIT: i32 = 100;
const HEIGHT_INCREASE_LIMIT: i32 = 40;

pub struct GeoEngine {
    /// 32x32 grid; `None` = no geodata: everything is passable and `worldZ` is
    /// echoed back.
    regions: Vec<Option<Region>>,
    pub doors: doors::DoorGrid,
    pub fences: fences::FenceGrid,
    /// Runtime NSWE edits over the immutable regions, keyed by `(geo_x, geo_y,
    /// nearest_z)`.
    nswe_overrides: std::sync::RwLock<rustc_hash::FxHashMap<(i32, i32, i32), u8>>,
    has_overrides: std::sync::atomic::AtomicBool,
    /// When off, `is_completely_blocked` answers `false`. Cleared when no
    /// region loaded.
    pub path_finding: bool,
    /// `can_move_to_target` then refuses a line through any cell not open on
    /// all four sides.
    pub avoid_obstructed_path_nodes: bool,
}

impl GeoEngine {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            regions: (0..GEO_REGIONS).map(|_| None).collect(),
            doors: doors::DoorGrid::default(),
            fences: FenceGrid::default(),
            nswe_overrides: std::sync::RwLock::new(rustc_hash::FxHashMap::default()),
            has_overrides: std::sync::atomic::AtomicBool::new(false),
            path_finding: true,
            avoid_obstructed_path_nodes: true,
        }
    }

    /// The z a NSWE edit is keyed by: not always `get_nearest_z` on a
    /// multilayer cell.
    fn nswe_layer_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.region(geo_x, geo_y)
            .map_or(world_z, |r| r.nearest_layer_z(geo_x, geo_y, world_z))
    }

    /// `NSWE_ALL` on unloaded geodata.
    ///
    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32) -> u8 {
        if self
            .has_overrides
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let nz = self.nswe_layer_z(geo_x, geo_y, world_z);
            if let Some(&ov) = self.nswe_overrides.read().unwrap().get(&(geo_x, geo_y, nz)) {
                return ov;
            }
        }
        self.region(geo_x, geo_y)
            .map_or(NSWE_ALL, |r| r.nearest_nswe(geo_x, geo_y, world_z))
    }

    pub fn set_nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, nswe: u8) {
        self.edit_nswe(geo_x, geo_y, world_z, |cur| cur | nswe);
    }

    pub fn unset_nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, nswe: u8) {
        self.edit_nswe(geo_x, geo_y, world_z, |cur| cur & !nswe);
    }

    fn edit_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, f: impl FnOnce(u8) -> u8) {
        let cur = self.nearest_nswe(geo_x, geo_y, world_z);
        let nz = self.nswe_layer_z(geo_x, geo_y, world_z);
        self.nswe_overrides
            .write()
            .unwrap()
            .insert((geo_x, geo_y, nz), f(cur));
        self.has_overrides
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn override_count(&self) -> usize {
        self.nswe_overrides.read().unwrap().len()
    }

    pub fn loaded_tiles(&self) -> Vec<(i32, i32)> {
        (0..GEO_REGIONS_X)
            .flat_map(|x| (0..GEO_REGIONS_Y).map(move |y| (x, y)))
            .filter(|&(x, y)| self.regions[tile_slot(x, y)].is_some())
            .collect()
    }

    /// `None` when the tile has no geodata, else whether the write succeeded.
    ///
    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn save_region(&self, tile_x: i32, tile_y: i32, dir: &Path) -> Option<bool> {
        if !(0..GEO_REGIONS_X).contains(&tile_x) || !(0..GEO_REGIONS_Y).contains(&tile_y) {
            return None;
        }
        let region = self.regions[tile_slot(tile_x, tile_y)].as_ref()?;
        let (min_x, min_y) = (tile_x * REGION_CELLS_X, tile_y * REGION_CELLS_Y);
        let edits: rustc_hash::FxHashMap<(i32, i32, i32), u8> = self
            .nswe_overrides
            .read()
            .unwrap()
            .iter()
            .filter(|((gx, gy, _), _)| {
                (min_x..min_x + REGION_CELLS_X).contains(gx)
                    && (min_y..min_y + REGION_CELLS_Y).contains(gy)
            })
            .map(|(&k, &v)| (k, v))
            .collect();
        Some(region.save_to_file(&dir.join(format!("{tile_x}_{tile_y}.l2j")), &edits))
    }

    /// Returns `((tile_x, tile_y), (min_x, min_y), (max_x, max_y))`, the bounds
    /// in world coordinates.
    pub fn geomap_tile(&self, world_x: i32, world_y: i32) -> ((i32, i32), (i32, i32), (i32, i32)) {
        let tile_x = self.get_geo_x(world_x) / REGION_CELLS_X;
        let tile_y = self.get_geo_y(world_y) / REGION_CELLS_Y;
        let (size_x, size_y) = (REGION_CELLS_X * 16, REGION_CELLS_Y * 16);
        let min_x = tile_x * size_x + WORLD_MIN_X;
        let min_y = tile_y * size_y + WORLD_MIN_Y;
        (
            (tile_x, tile_y),
            (min_x, min_y),
            (min_x + size_x - 1, min_y + size_y - 1),
        )
    }

    pub fn load(geodata_path: &Path) -> Self {
        let mut engine = Self::empty();
        let mut loaded = 0;
        for region_x in TILE_X_MIN..=TILE_X_MAX {
            for region_y in TILE_Y_MIN..=TILE_Y_MAX {
                let file = geodata_path.join(format!("{region_x}_{region_y}.l2j"));
                if !file.exists() {
                    continue;
                }
                match Region::load(&file) {
                    Ok(region) => {
                        engine.regions[tile_slot(region_x, region_y)] = Some(region);
                        loaded += 1;
                    }
                    Err(e) => warn!("GeoEngine: failed to load {}: {e}", file.display()),
                }
            }
        }
        info!("GeoEngine: Loaded {loaded} regions.");
        engine
    }

    pub fn set_region(&mut self, region_x: i32, region_y: i32, region: Region) {
        self.regions[tile_slot(region_x, region_y)] = Some(region);
    }

    fn region(&self, geo_x: i32, geo_y: i32) -> Option<&Region> {
        let (tile_x, tile_y) = (geo_x / REGION_CELLS_X, geo_y / REGION_CELLS_Y);
        // A `tile_y` past the grid would be a tile of the next column.
        if geo_x < 0 || geo_y < 0 || tile_y >= GEO_REGIONS_Y {
            return None;
        }
        self.regions.get(tile_slot(tile_x, tile_y))?.as_ref()
    }

    pub fn get_geo_x(&self, world_x: i32) -> i32 {
        world_x.saturating_sub(WORLD_MIN_X) / 16
    }

    pub fn get_geo_y(&self, world_y: i32) -> i32 {
        world_y.saturating_sub(WORLD_MIN_Y) / 16
    }

    pub fn get_world_x(&self, geo_x: i32) -> i32 {
        (geo_x * 16) + WORLD_MIN_X + 8
    }

    pub fn get_world_y(&self, geo_y: i32) -> i32 {
        (geo_y * 16) + WORLD_MIN_Y + 8
    }

    pub fn has_geo_pos(&self, geo_x: i32, geo_y: i32) -> bool {
        self.region(geo_x, geo_y).is_some()
    }

    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn check_nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, nswe: u8) -> bool {
        if self
            .has_overrides
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let nz = self.nswe_layer_z(geo_x, geo_y, world_z);
            if let Some(&ov) = self.nswe_overrides.read().unwrap().get(&(geo_x, geo_y, nz)) {
                return (ov & nswe) == nswe;
            }
        }
        self.region(geo_x, geo_y)
            .is_none_or(|r| r.check_nearest_nswe(geo_x, geo_y, world_z, nswe))
    }

    pub fn get_nearest_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.region(geo_x, geo_y)
            .map_or(world_z, |r| r.nearest_z(geo_x, geo_y, world_z))
    }

    pub fn get_next_lower_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.region(geo_x, geo_y)
            .map_or(world_z, |r| r.next_lower_z(geo_x, geo_y, world_z))
    }

    pub fn get_next_higher_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.region(geo_x, geo_y)
            .map_or(world_z, |r| r.next_higher_z(geo_x, geo_y, world_z))
    }

    /// Each neighbour is asked through its own region: a region's block index
    /// wraps at its edge.
    pub fn check_nearest_nswe_anti_corner_cut(
        &self,
        geo_x: i32,
        geo_y: i32,
        world_z: i32,
        nswe: u8,
    ) -> bool {
        let mut can = true;
        if (nswe & NSWE_NORTH_EAST) == NSWE_NORTH_EAST {
            can = self.check_nearest_nswe(geo_x, geo_y - 1, world_z, NSWE_EAST)
                && self.check_nearest_nswe(geo_x + 1, geo_y, world_z, NSWE_NORTH);
        }
        if can && (nswe & NSWE_NORTH_WEST) == NSWE_NORTH_WEST {
            can = self.check_nearest_nswe(geo_x, geo_y - 1, world_z, NSWE_WEST)
                && self.check_nearest_nswe(geo_x - 1, geo_y, world_z, NSWE_NORTH);
        }
        if can && (nswe & NSWE_SOUTH_EAST) == NSWE_SOUTH_EAST {
            can = self.check_nearest_nswe(geo_x, geo_y + 1, world_z, NSWE_EAST)
                && self.check_nearest_nswe(geo_x + 1, geo_y, world_z, NSWE_SOUTH);
        }
        if can && (nswe & NSWE_SOUTH_WEST) == NSWE_SOUTH_WEST {
            can = self.check_nearest_nswe(geo_x, geo_y + 1, world_z, NSWE_WEST)
                && self.check_nearest_nswe(geo_x - 1, geo_y, world_z, NSWE_SOUTH);
        }
        can && self.check_nearest_nswe(geo_x, geo_y, world_z, nswe)
    }

    pub fn is_completely_blocked(&self, geo_x: i32, geo_y: i32, world_z: i32) -> bool {
        self.path_finding
            && self.has_geo_pos(geo_x, geo_y)
            && self.nearest_nswe(geo_x, geo_y, world_z) & NSWE_ALL == 0
    }

    pub fn has_geo(&self, world_x: i32, world_y: i32) -> bool {
        self.has_geo_pos(self.get_geo_x(world_x), self.get_geo_y(world_y))
    }

    pub fn get_height(&self, world_x: i32, world_y: i32, world_z: i32) -> i32 {
        self.get_nearest_z(self.get_geo_x(world_x), self.get_geo_y(world_y), world_z)
    }

    /// Snaps z onto the geodata surface unless that is more than 100 units from
    /// the requested z.
    pub fn get_spawn_height(&self, world_x: i32, world_y: i32, world_z: i32) -> i32 {
        let geo_x = self.get_geo_x(world_x);
        let geo_y = self.get_geo_y(world_y);
        if !self.has_geo_pos(geo_x, geo_y) {
            return world_z;
        }
        let next_lower_z = self.get_next_lower_z(geo_x, geo_y, world_z + 20);
        if (next_lower_z - world_z).abs() <= SPAWN_Z_DELTA_LIMIT {
            next_lower_z
        } else {
            world_z
        }
    }

    /// The ground if the step is enterable, otherwise the top of the next
    /// obstacle.
    fn get_los_geo_z(
        &self,
        prev_x: i32,
        prev_y: i32,
        prev_geo_z: i32,
        cur_x: i32,
        cur_y: i32,
        nswe: u8,
    ) -> i32 {
        if self.check_nearest_nswe_anti_corner_cut(prev_x, prev_y, prev_geo_z, nswe) {
            self.get_nearest_z(cur_x, cur_y, prev_geo_z)
        } else {
            self.get_next_higher_z(cur_x, cur_y, prev_geo_z)
        }
    }

    /// Only `instance`'s doors block; 0 is the world.
    pub fn within(&self, instance: i32) -> GeoView<'_> {
        GeoView {
            geo: self,
            instance,
        }
    }

    pub fn can_see_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        self.within(0).can_see_target(x, y, z, tx, ty, tz)
    }

    pub fn get_valid_location(
        &self,
        x: i32,
        y: i32,
        z: i32,
        tx: i32,
        ty: i32,
        tz: i32,
    ) -> (i32, i32, i32) {
        self.within(0).get_valid_location(x, y, z, tx, ty, tz)
    }

    pub fn can_move_to_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        self.within(0).can_move_to_target(x, y, z, tx, ty, tz)
    }
}

#[derive(Clone, Copy)]
pub struct GeoView<'a> {
    geo: &'a GeoEngine,
    instance: i32,
}

impl std::ops::Deref for GeoView<'_> {
    type Target = GeoEngine;

    fn deref(&self) -> &GeoEngine {
        self.geo
    }
}

impl GeoView<'_> {
    /// Sight passes over obstacles up to 48 units above the line.
    #[must_use]
    pub fn can_see_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        if self
            .doors
            .check_doors_between(self.instance, (x, y, z), (tx, ty, tz), true)
            || self
                .fences
                .check_between(self.instance, (x, y, z), (tx, ty, tz))
        {
            return false;
        }
        let mut geo_x = self.get_geo_x(x);
        let mut geo_y = self.get_geo_y(y);
        let mut t_geo_x = self.get_geo_x(tx);
        let mut t_geo_y = self.get_geo_y(ty);
        let mut nearest_from_z = self.get_nearest_z(geo_x, geo_y, z);
        let mut nearest_to_z = self.get_nearest_z(t_geo_x, t_geo_y, tz);

        if geo_x == t_geo_x && geo_y == t_geo_y {
            return !self.has_geo_pos(t_geo_x, t_geo_y) || nearest_from_z == nearest_to_z;
        }

        // Always trace from the higher end downwards.
        if nearest_to_z > nearest_from_z {
            std::mem::swap(&mut nearest_from_z, &mut nearest_to_z);
            std::mem::swap(&mut geo_x, &mut t_geo_x);
            std::mem::swap(&mut geo_y, &mut t_geo_y);
        }

        let mut line =
            GridLineIterator3D::new(geo_x, geo_y, nearest_from_z, t_geo_x, t_geo_y, nearest_to_z);
        line.advance();
        let mut prev_x = line.x();
        let mut prev_y = line.y();
        let mut prev_geo_z = line.z();
        let mut pt_index = 0;

        while line.advance() {
            let cur_x = line.x();
            let cur_y = line.y();
            if cur_x == prev_x && cur_y == prev_y {
                continue;
            }
            let bee_cur_z = line.z();
            let mut cur_geo_z = prev_geo_z;

            if self.has_geo_pos(cur_x, cur_y) {
                let nswe = compute_nswe(prev_x, prev_y, cur_x, cur_y);
                cur_geo_z = self.get_los_geo_z(prev_x, prev_y, prev_geo_z, cur_x, cur_y, nswe);
                let max_height = if pt_index < ELEVATED_SEE_OVER_DISTANCE {
                    nearest_from_z + MAX_SEE_OVER_HEIGHT
                } else {
                    bee_cur_z + MAX_SEE_OVER_HEIGHT
                };
                let mut can_see_through = false;
                if cur_geo_z <= max_height {
                    if (nswe & NSWE_NORTH_EAST) == NSWE_NORTH_EAST {
                        let north = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x,
                            prev_y - 1,
                            NSWE_EAST,
                        );
                        let east = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x + 1,
                            prev_y,
                            NSWE_NORTH,
                        );
                        can_see_through = north <= max_height
                            && east <= max_height
                            && north <= self.get_nearest_z(prev_x, prev_y - 1, bee_cur_z)
                            && east <= self.get_nearest_z(prev_x + 1, prev_y, bee_cur_z);
                    } else if (nswe & NSWE_NORTH_WEST) == NSWE_NORTH_WEST {
                        let north = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x,
                            prev_y - 1,
                            NSWE_WEST,
                        );
                        let west = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x - 1,
                            prev_y,
                            NSWE_NORTH,
                        );
                        can_see_through = north <= max_height
                            && west <= max_height
                            && north <= self.get_nearest_z(prev_x, prev_y - 1, bee_cur_z)
                            && west <= self.get_nearest_z(prev_x - 1, prev_y, bee_cur_z);
                    } else if (nswe & NSWE_SOUTH_EAST) == NSWE_SOUTH_EAST {
                        let south = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x,
                            prev_y + 1,
                            NSWE_EAST,
                        );
                        let east = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x + 1,
                            prev_y,
                            NSWE_SOUTH,
                        );
                        can_see_through = south <= max_height
                            && east <= max_height
                            && south <= self.get_nearest_z(prev_x, prev_y + 1, bee_cur_z)
                            && east <= self.get_nearest_z(prev_x + 1, prev_y, bee_cur_z);
                    } else if (nswe & NSWE_SOUTH_WEST) == NSWE_SOUTH_WEST {
                        let south = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x,
                            prev_y + 1,
                            NSWE_WEST,
                        );
                        let west = self.get_los_geo_z(
                            prev_x,
                            prev_y,
                            prev_geo_z,
                            prev_x - 1,
                            prev_y,
                            NSWE_SOUTH,
                        );
                        can_see_through = south <= max_height
                            && west <= max_height
                            && south <= self.get_nearest_z(prev_x, prev_y + 1, bee_cur_z)
                            && west <= self.get_nearest_z(prev_x - 1, prev_y, bee_cur_z);
                    } else {
                        can_see_through = true;
                    }
                }
                if !can_see_through {
                    return false;
                }
            }

            prev_x = cur_x;
            prev_y = cur_y;
            prev_geo_z = cur_geo_z;
            pt_index += 1;
        }
        true
    }

    fn nearest_cell(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        let geo_x = self.get_geo_x(x);
        let geo_y = self.get_geo_y(y);
        (geo_x, geo_y, self.get_nearest_z(geo_x, geo_y, z))
    }

    fn is_barred(&self, from: (i32, i32, i32), to: (i32, i32, i32)) -> bool {
        self.doors
            .check_doors_between(self.instance, from, to, false)
            || self.fences.check_between(self.instance, from, to)
    }

    /// `Ok` is the last cell, at the height the walk reached it on; if the walk
    /// is stopped, `Err` is the last walkable cell.
    fn walk_cells(
        &self,
        from: (i32, i32, i32),
        to: (i32, i32, i32),
        is_shut: impl Fn(i32, i32, i32) -> bool,
    ) -> Result<(i32, i32, i32), (i32, i32, i32)> {
        let mut line = GridLineIterator2D::new(from.0, from.1, to.0, to.1);
        line.advance();
        let mut prev_x = line.x();
        let mut prev_y = line.y();
        let mut prev_z = from.2;

        while line.advance() {
            let cur_x = line.x();
            let cur_y = line.y();
            let cur_z = self.get_nearest_z(cur_x, cur_y, prev_z);
            if cur_z - prev_z > HEIGHT_INCREASE_LIMIT
                || (self.has_geo_pos(prev_x, prev_y)
                    && (is_shut(cur_x, cur_y, cur_z)
                        || !self.check_nearest_nswe_anti_corner_cut(
                            prev_x,
                            prev_y,
                            prev_z,
                            compute_nswe(prev_x, prev_y, cur_x, cur_y),
                        )))
            {
                return Err((prev_x, prev_y, prev_z));
            }
            prev_x = cur_x;
            prev_y = cur_y;
            prev_z = cur_z;
        }
        Ok((prev_x, prev_y, prev_z))
    }

    /// A closed door or fence across the line keeps the mover at the origin.
    #[must_use]
    pub fn get_valid_location(
        &self,
        x: i32,
        y: i32,
        z: i32,
        tx: i32,
        ty: i32,
        tz: i32,
    ) -> (i32, i32, i32) {
        let from = self.nearest_cell(x, y, z);
        let to = self.nearest_cell(tx, ty, tz);
        if self.is_barred((x, y, from.2), (tx, ty, to.2)) {
            return (x, y, self.get_height(x, y, from.2));
        }

        let is_shut = |x, y, z| self.is_completely_blocked(x, y, z);
        match self.walk_cells(from, to, is_shut) {
            Err((last_x, last_y, last_z)) => {
                (self.get_world_x(last_x), self.get_world_y(last_y), last_z)
            }
            // Different floor reached than requested — stay at the origin.
            Ok((end_x, end_y, end_z)) if self.has_geo_pos(end_x, end_y) && end_z != to.2 => {
                (x, y, from.2)
            }
            Ok(_) => (tx, ty, to.2),
        }
    }

    #[must_use]
    pub fn can_move_to_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        let from = self.nearest_cell(x, y, z);
        let to = self.nearest_cell(tx, ty, tz);
        if self.is_barred((x, y, from.2), (tx, ty, to.2)) {
            return false;
        }

        let is_shut = |x, y, z| {
            self.avoid_obstructed_path_nodes && !self.check_nearest_nswe(x, y, z, NSWE_ALL)
        };
        self.walk_cells(from, to, is_shut)
            .is_ok_and(|(end_x, end_y, end_z)| !self.has_geo_pos(end_x, end_y) || end_z == to.2)
    }
}

/// The two points must differ in x or y.
fn compute_nswe(last_x: i32, last_y: i32, x: i32, y: i32) -> u8 {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (x.cmp(&last_x), y.cmp(&last_y)) {
        (Greater, Greater) => NSWE_SOUTH_EAST,
        (Greater, Less) => NSWE_NORTH_EAST,
        (Greater, Equal) => NSWE_EAST,
        (Less, Greater) => NSWE_SOUTH_WEST,
        (Less, Less) => NSWE_NORTH_WEST,
        (Less, Equal) => NSWE_WEST,
        (Equal, Greater) => NSWE_SOUTH,
        (Equal, Less) => NSWE_NORTH,
        (Equal, Equal) => unreachable!("computeNswe called with identical points"),
    }
}

/// # Panics
///
/// Never in practice: the image built here is always a well-formed one.
pub fn synthetic_region(f: impl Fn(i32, i32) -> (i16, u8)) -> Region {
    use region::encode_cell;
    let mut img =
        Vec::with_capacity(region::REGION_BLOCKS as usize * (1 + region::BLOCK_CELLS as usize * 2));
    for bx in 0..region::REGION_BLOCKS_X {
        for by in 0..region::REGION_BLOCKS_Y {
            img.push(1u8);
            for cx in 0..region::BLOCK_CELLS_X {
                for cy in 0..region::BLOCK_CELLS_Y {
                    let (h, nswe) = f(bx * 8 + cx, by * 8 + cy);
                    img.extend_from_slice(&encode_cell(h, nswe).to_le_bytes());
                }
            }
        }
    }
    Region::from_owned(img).expect("synthetic region image is well-formed")
}

#[must_use]
pub fn wall_column(x: i32, _y: i32) -> (i16, u8) {
    if x == 10 {
        (200, 0)
    } else if x == 9 {
        (0, NSWE_ALL & !NSWE_EAST)
    } else {
        (0, NSWE_ALL)
    }
}

/// 32 high, under `MAX_SEE_OVER_HEIGHT`: sight passes over it but movement is
/// blocked.
#[must_use]
pub fn fence_column(x: i32, y: i32) -> (i16, u8) {
    match wall_column(x, y) {
        (200, nswe) => (32, nswe),
        cell => cell,
    }
}

/// Keep the scene far from the region edges: cells outside a loaded region are
/// passable, so a wall there can be walked around.
pub fn wall_column_with_gap(gap: std::ops::Range<i32>) -> impl Fn(i32, i32) -> (i16, u8) {
    move |x, y| {
        if gap.contains(&y) {
            (0, NSWE_ALL)
        } else {
            wall_column(x, y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const BASE_GEO_X: i32 = 11 * REGION_CELLS_X;
    pub(crate) const BASE_GEO_Y: i32 = 10 * REGION_CELLS_Y;

    fn engine_with(f: impl Fn(i32, i32) -> (i16, u8)) -> GeoEngine {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(f));
        engine
    }

    pub(crate) fn world(g: &GeoEngine, cx: i32, cy: i32) -> (i32, i32) {
        (
            g.get_world_x(BASE_GEO_X + cx),
            g.get_world_y(BASE_GEO_Y + cy),
        )
    }

    #[test]
    fn runtime_nswe_override_edits_passability() {
        let g = engine_with(|_, _| (0, NSWE_ALL));
        let (gx, gy, z) = (BASE_GEO_X + 5, BASE_GEO_Y + 5, 0);
        assert!(g.has_geo_pos(gx, gy));
        assert!(
            g.check_nearest_nswe(gx, gy, z, NSWE_NORTH),
            "open before edit"
        );

        g.unset_nearest_nswe(gx, gy, z, NSWE_NORTH);
        assert!(
            !g.check_nearest_nswe(gx, gy, z, NSWE_NORTH),
            "north blocked after //geodisablenorth"
        );
        assert!(
            g.check_nearest_nswe(gx, gy, z, NSWE_SOUTH),
            "other directions untouched"
        );
        assert_eq!(g.override_count(), 1, "one cell edited");

        g.set_nearest_nswe(gx, gy, z, NSWE_NORTH);
        assert!(
            g.check_nearest_nswe(gx, gy, z, NSWE_NORTH),
            "north re-enabled after //geoenablenorth"
        );

        assert!(
            g.check_nearest_nswe(gx + 1, gy, z, NSWE_ALL),
            "neighbour cell unaffected"
        );
    }

    #[test]
    fn coordinate_transforms_round_trip() {
        let g = GeoEngine::empty();
        // Giran (82698, 148638) is in region file 22_22: world tile 20_18 is
        // the grid origin, then 2 tiles east and 4 south.
        let gx = g.get_geo_x(82698);
        let gy = g.get_geo_y(148_638);
        assert_eq!(gx / REGION_CELLS_X, 22);
        assert_eq!(gy / REGION_CELLS_Y, 22);
        assert!((g.get_world_x(gx) - 82698).abs() <= 16);
        assert!((g.get_world_y(gy) - 148_638).abs() <= 16);
    }

    #[test]
    fn wall_blocks_los_and_movement() {
        let g = engine_with(wall_column);
        let (x0, y0) = world(&g, 5, 5);
        let (x1, y1) = world(&g, 15, 5);
        assert!(
            !g.can_see_target(x0, y0, 0, x1, y1, 0),
            "wall must block LOS"
        );
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));
        let (vx, vy, vz) = g.get_valid_location(x0, y0, 0, x1, y1, 0);
        assert_eq!((vx, vy, vz), (g.get_world_x(BASE_GEO_X + 9), y0, 0));
        let (x2, y2) = world(&g, 8, 5);
        assert!(g.can_see_target(x0, y0, 0, x2, y2, 0));
        assert!(g.can_move_to_target(x0, y0, 0, x2, y2, 0));
        assert_eq!(g.get_valid_location(x0, y0, 0, x2, y2, 0), (x2, y2, 0));
    }

    #[test]
    fn low_fence_allows_sight_but_not_movement() {
        let g = engine_with(fence_column);
        let (x0, y0) = world(&g, 5, 5);
        let (x1, y1) = world(&g, 15, 5);
        assert!(g.can_see_target(x0, y0, 0, x1, y1, 0), "48-unit see-over");
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));
    }

    fn east_line(g: &GeoEngine) -> ((i32, i32), (i32, i32)) {
        (world(g, 5, 5), world(g, 15, 5))
    }

    #[test]
    fn round12_north_west_corner_cut_reads_the_west_cell() {
        let g = engine_with(|x, y| {
            if (x, y) == (4, 5) {
                (0, NSWE_ALL & !NSWE_NORTH)
            } else {
                (0, NSWE_ALL)
            }
        });
        let (gx, gy) = (BASE_GEO_X + 5, BASE_GEO_Y + 5);
        assert!(!g.check_nearest_nswe_anti_corner_cut(gx, gy, 0, NSWE_NORTH_WEST));
        assert!(g.check_nearest_nswe_anti_corner_cut(gx, gy, 0, NSWE_NORTH_EAST));
        assert!(g.check_nearest_nswe_anti_corner_cut(gx, gy, 0, NSWE_SOUTH_WEST));
    }

    #[test]
    fn round12_a_ledge_over_40_stops_a_straight_walk() {
        let ledge = |h: i16| move |x: i32, _y: i32| (if x >= 10 { h } else { 0 }, NSWE_ALL);
        let g = engine_with(ledge(48));
        let ((x0, y0), (x1, y1)) = east_line(&g);
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 48));
        assert_eq!(
            g.get_valid_location(x0, y0, 0, x1, y1, 48),
            (g.get_world_x(BASE_GEO_X + 9), y0, 0)
        );
        assert!(g.can_move_to_target(x1, y1, 48, x0, y0, 0), "down is fine");

        let g = engine_with(ledge(40));
        assert!(g.can_move_to_target(x0, y0, 0, x1, y1, 40));
        assert_eq!(g.get_valid_location(x0, y0, 0, x1, y1, 40), (x1, y1, 40));
    }

    #[test]
    fn round12_avoid_obstructed_path_nodes_refuses_a_half_open_cell() {
        let mut g = engine_with(|x, _| {
            if x == 10 {
                (0, NSWE_ALL & !NSWE_NORTH)
            } else {
                (0, NSWE_ALL)
            }
        });
        let ((x0, y0), (x1, y1)) = east_line(&g);
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));
        assert_eq!(g.get_valid_location(x0, y0, 0, x1, y1, 0), (x1, y1, 0));
        g.avoid_obstructed_path_nodes = false;
        assert!(g.can_move_to_target(x0, y0, 0, x1, y1, 0));
    }

    #[test]
    fn round12_a_sealed_cell_stops_get_valid_location_before_it() {
        let mut g = engine_with(|x, _| if x == 10 { (0, 0) } else { (0, NSWE_ALL) });
        let ((x0, y0), (x1, y1)) = east_line(&g);
        let (gx, gy) = (BASE_GEO_X + 10, BASE_GEO_Y + 5);
        assert!(g.is_completely_blocked(gx, gy, 0));
        assert_eq!(
            g.get_valid_location(x0, y0, 0, x1, y1, 0),
            (g.get_world_x(BASE_GEO_X + 9), y0, 0)
        );
        g.path_finding = false;
        assert!(!g.is_completely_blocked(gx, gy, 0));
        assert_eq!(
            g.get_valid_location(x0, y0, 0, x1, y1, 0),
            (g.get_world_x(BASE_GEO_X + 10), y0, 0)
        );
    }

    #[test]
    fn empty_engine_behaves_like_null_region() {
        let g = GeoEngine::empty();
        assert!(!g.has_geo(82698, 148_638));
        assert_eq!(g.get_height(82698, 148_638, -3473), -3473);
        assert!(g.can_see_target(0, 0, 0, 5000, 5000, 500));
        assert!(g.can_move_to_target(0, 0, 0, 5000, 5000, 500));
        assert_eq!(
            g.get_valid_location(0, 0, 0, 5000, 5000, 500),
            (5000, 5000, 500)
        );
        assert_eq!(g.get_spawn_height(82698, 148_638, -3473), -3473);
    }
}
