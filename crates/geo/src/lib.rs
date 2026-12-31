//! Port of `geoengine/GeoEngine` + `geoengine/geodata/GeoData` — geodata
//! loading from the stock `.l2j` region files and the position-validation
//! queries built on it (`canSeeTarget`, `canMoveToTarget`,
//! `getValidLocation`, spawn heights).
//!
//! Pathfinding (`PathFinding`) lives in [`path`] and runs on the
//! dedicated [`worker`] thread. Door collision lives in [`doors`] — closed
//! doors block LOS/movement via the segment checks Java runs at the head of
//! these queries (G12). Runtime NSWE editing (the `//geoenable*`/
//! `//geodisable*` admin commands) layers over the immutable regions through
//! the override map, and [`GeoEngine::save_region`] writes those edits back
//! out in the `.l2j` on-disk format. Fences are in [`fences`].
//!
//! The `geo` crate may depend on `data` only (and external crates); it never
//! names `db`, `network` or `gameserver` (docs/CONVENTIONS.md).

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

/// `geodata/Cell` NSWE bits.
pub const NSWE_EAST: u8 = 1 << 0;
pub const NSWE_WEST: u8 = 1 << 1;
pub const NSWE_SOUTH: u8 = 1 << 2;
pub const NSWE_NORTH: u8 = 1 << 3;
pub const NSWE_NORTH_EAST: u8 = NSWE_NORTH | NSWE_EAST;
pub const NSWE_NORTH_WEST: u8 = NSWE_NORTH | NSWE_WEST;
pub const NSWE_SOUTH_EAST: u8 = NSWE_SOUTH | NSWE_EAST;
pub const NSWE_SOUTH_WEST: u8 = NSWE_SOUTH | NSWE_WEST;
pub const NSWE_ALL: u8 = NSWE_EAST | NSWE_WEST | NSWE_SOUTH | NSWE_NORTH;

/// `GeoData.WORLD_MIN_X/Y`: geo-grid origin. Note these are *not*
/// `World.WORLD_X/Y_MIN` — the geo grid is anchored at map tile (0,0)
/// (world tile numbering has tile 20 at world x=0), so a region file's
/// `x_y` filename equals `geoX / REGION_CELLS_X` directly.
pub const WORLD_MIN_X: i32 = -655_360;
pub const WORLD_MIN_Y: i32 = -589_824;

/// `GeoData.GEO_REGIONS_X/Y`.
const GEO_REGIONS_X: i32 = 32;
const GEO_REGIONS_Y: i32 = 32;
const GEO_REGIONS: usize = (GEO_REGIONS_X * GEO_REGIONS_Y) as usize;

/// A tile's place in [`GeoEngine::regions`]; past the end for one below 0.
fn tile_slot(tile_x: i32, tile_y: i32) -> usize {
    (tile_x * GEO_REGIONS_Y + tile_y).cast_unsigned() as usize
}

/// `GeoEngine`'s LOS tuning constants.
const ELEVATED_SEE_OVER_DISTANCE: i32 = 2;
const MAX_SEE_OVER_HEIGHT: i32 = 48;
const SPAWN_Z_DELTA_LIMIT: i32 = 100;
/// `GeoEngine.HEIGHT_INCREASE_LIMIT`: the largest rise one cell step of a
/// straight walk may take (`getValidLocation`, `canMoveToTarget`).
const HEIGHT_INCREASE_LIMIT: i32 = 40;

pub struct GeoEngine {
    /// 32×32 grid; `None` = no geodata (Java `NullRegion`: everything passable
    /// and `worldZ` echoed back).
    regions: Vec<Option<Region>>,
    /// Door collision polygons + open flags (registered at boot before the
    /// engine is shared; open flags are atomics, flipped through `&self`).
    pub doors: doors::DoorGrid,
    /// `FenceData`'s live fences, checked next to the doors.
    pub fences: fences::FenceGrid,
    /// Runtime NSWE edits (admin `//geoenable*`/`//geodisable*`), keyed by
    /// `(geo_x, geo_y, nearest_z)` → the cell's overridden NSWE bits. The base
    /// regions are immutable (mmap/shared), so edits layer on top here.
    /// [`has_overrides`](Self::has_overrides) gates the query hot path so an
    /// unedited engine never touches the lock.
    nswe_overrides: std::sync::RwLock<rustc_hash::FxHashMap<(i32, i32, i32), u8>>,
    has_overrides: std::sync::atomic::AtomicBool,
    /// `GeoEngineConfig.PATHFINDING > 0` as the engine itself reads it:
    /// `isCompletelyBlocked` answers `false` without it. Set at boot from
    /// `GeoEngine.ini` (and cleared, like Java, when no region loaded).
    pub path_finding: bool,
    /// `GeoEngineConfig.AVOID_OBSTRUCTED_PATH_NODES` (`AvoidObstructedPathNodes`,
    /// default true): `canMoveToTarget` refuses a line through any cell that is
    /// not open on all four sides.
    pub avoid_obstructed_path_nodes: bool,
}

impl GeoEngine {
    /// No geodata at all — every query behaves like Java's `NullRegion`.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            regions: (0..GEO_REGIONS).map(|_| None).collect(),
            doors: doors::DoorGrid::default(),
            fences: FenceGrid::default(),
            nswe_overrides: std::sync::RwLock::new(rustc_hash::FxHashMap::default()),
            has_overrides: std::sync::atomic::AtomicBool::new(false),
            // `GeoEngine.ini`'s shipped values (`PathFinding = 2`,
            // `AvoidObstructedPathNodes = True`).
            path_finding: true,
            avoid_obstructed_path_nodes: true,
        }
    }

    /// The z a runtime NSWE edit is keyed by: the layer Java's
    /// `checkNearestNswe`/`setNearestNswe` touch (`getNearestLayer`), which is
    /// not always [`get_nearest_z`](Self::get_nearest_z) on a multilayer cell.
    fn nswe_layer_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.region(geo_x, geo_y)
            .map_or(world_z, |r| r.nearest_layer_z(geo_x, geo_y, world_z))
    }

    /// The effective NSWE bits of the cell nearest `world_z` (runtime override
    /// if edited, else the base region; `NSWE_ALL` on unloaded geodata).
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

    /// Admin `//geoenable<dir>` — OR `nswe` into the nearest cell's flags.
    pub fn set_nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, nswe: u8) {
        self.edit_nswe(geo_x, geo_y, world_z, |cur| cur | nswe);
    }

    /// Admin `//geodisable<dir>` — clear `nswe` from the nearest cell's flags.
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

    /// Number of runtime NSWE edits currently applied (admin `//geosave`).
    ///
    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn override_count(&self) -> usize {
        self.nswe_overrides.read().unwrap().len()
    }

    /// The region-file tiles that carry geodata, in `x_y` order — Java's
    /// `//geosaveall` sweep, which walks every tile and skips `NullRegion`s.
    pub fn loaded_tiles(&self) -> Vec<(i32, i32)> {
        (0..GEO_REGIONS_X)
            .flat_map(|x| (0..GEO_REGIONS_Y).map(move |y| (x, y)))
            .filter(|&(x, y)| self.regions[tile_slot(x, y)].is_some())
            .collect()
    }

    /// Java `Region.saveToFile` for one tile: write `{x}_{y}.l2j` into `dir`
    /// with this tile's runtime NSWE edits folded into the cells they changed.
    /// `None` when the tile has no geodata (Java's `NullRegion` branch —
    /// "Could not find region"), else whether the write succeeded.
    ///
    /// # Panics
    ///
    /// When a thread died while it changed the runtime edits.
    pub fn save_region(&self, tile_x: i32, tile_y: i32, dir: &Path) -> Option<bool> {
        // Out-of-grid tiles read as "no region", like `region()` — a GM standing
        // at an absurd coordinate must not index past the tile array.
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

    /// Admin `//geomap` — the geodata tile (region file) coords a world position
    /// falls in, plus that tile's world bounds: `((tile_x, tile_y), (min_x,
    /// min_y), (max_x, max_y))`.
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

    /// Java `GeoEngine()` constructor: scan `geodata_path` for
    /// `{regionX}_{regionY}.l2j` over the world's tile range and mmap each
    /// file found. A missing directory or file is not an error (regions
    /// simply stay `None`); a corrupt file is skipped with a warning.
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

    /// Install a region directly (tests / geo editor).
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

    // --- Coordinate transforms (`GeoData`) ---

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

    // --- Cell queries (`GeoData`, `NullRegion` behaviour when unloaded) ---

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

    /// Java `checkNearestNsweAntiCornerCut`: a diagonal step also requires
    /// both adjacent cardinal cells to be enterable.
    ///
    /// J, fixed: Java asks every neighbour through the *origin's* region
    /// (`region.checkNearestNswe(geoX ± 1, …)`), whose block index wraps modulo
    /// the region, so at a region edge it reads a cell 2048 columns away (or,
    /// from a `NullRegion`, answers `true`). Each neighbour is asked through
    /// its own region here.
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

    /// Java `isCompletelyBlocked`: a cell with geodata whose nearest layer is
    /// closed on all four sides. Always `false` with pathfinding off.
    pub fn is_completely_blocked(&self, geo_x: i32, geo_y: i32, world_z: i32) -> bool {
        self.path_finding
            && self.has_geo_pos(geo_x, geo_y)
            && self.nearest_nswe(geo_x, geo_y, world_z) & NSWE_ALL == 0
    }

    // --- World-coordinate helpers ---

    /// Java `hasGeo(x, y)`.
    pub fn has_geo(&self, world_x: i32, world_y: i32) -> bool {
        self.has_geo_pos(self.get_geo_x(world_x), self.get_geo_y(world_y))
    }

    /// Java `getHeight`: nearest geodata z at a world position.
    pub fn get_height(&self, world_x: i32, world_y: i32, world_z: i32) -> i32 {
        self.get_nearest_z(self.get_geo_x(world_x), self.get_geo_y(world_y), world_z)
    }

    /// Java `getSpawnHeight`: snap a spawn z down onto the geodata surface,
    /// unless it is implausibly far (> 100 units) from the requested z.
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

    /// Java `getLosGeoZ`: the z the sight line is forced to at `(cur_x,
    /// cur_y)` — ground level if the step is enterable, otherwise the next
    /// obstacle top.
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

    /// The geodata as it is in `instance` (0: the world), whose doors block
    /// there and no others.
    pub fn within(&self, instance: i32) -> GeoView<'_> {
        GeoView {
            geo: self,
            instance,
        }
    }

    /// [`GeoView::can_see_target`] in the world.
    pub fn can_see_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        self.within(0).can_see_target(x, y, z, tx, ty, tz)
    }

    /// [`GeoView::get_valid_location`] in the world.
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

    /// [`GeoView::can_move_to_target`] in the world.
    pub fn can_move_to_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        self.within(0).can_move_to_target(x, y, z, tx, ty, tz)
    }
}

/// The geodata with one instance's doors ([`GeoEngine::within`]).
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
    /// Java `canSeeTarget(x, y, z, tx, ty, tz)` — line of sight along the
    /// geo-cell bee line, allowing sight over obstacles up to 48 units above
    /// the line. Closed doors occlude first (`checkIfDoorsBetween`, the
    /// double-face variant), then closed fences.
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

        // Fastpath: same cell.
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
        // First point is guaranteed available — our own position.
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

    /// The geo cell of a world location, at the layer nearest `z`.
    fn nearest_cell(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        let geo_x = self.get_geo_x(x);
        let geo_y = self.get_geo_y(y);
        (geo_x, geo_y, self.get_nearest_z(geo_x, geo_y, z))
    }

    /// Whether a closed door or a fence stands between two world locations.
    fn is_barred(&self, from: (i32, i32, i32), to: (i32, i32, i32)) -> bool {
        self.doors
            .check_doors_between(self.instance, from, to, false)
            || self.fences.check_between(self.instance, from, to)
    }

    /// Walks the straight line of cells from `from` to `to`. `Ok` is the last
    /// cell, at the height the walk reached it on. The walk stops at a sudden
    /// rise, at a cell `is_shut` refuses, or at a step the cell does not
    /// allow: `Err` is then the last walkable cell.
    fn walk_cells(
        &self,
        from: (i32, i32, i32),
        to: (i32, i32, i32),
        is_shut: impl Fn(i32, i32, i32) -> bool,
    ) -> Result<(i32, i32, i32), (i32, i32, i32)> {
        let mut line = GridLineIterator2D::new(from.0, from.1, to.0, to.1);
        line.advance(); // first point is our own cell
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

    /// Java `getValidLocation`: walk the cell line towards the destination and return the last
    /// walkable location — the destination itself if nothing blocks. A
    /// closed door or fence across the line keeps the mover at the origin.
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

        // A cell shut on every side stops the walk.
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

    /// Java `canMoveToTarget`: can a character walk
    /// the straight cell line from one location to the other? Closed doors
    /// and fences block (this is also the path worker's postfilter, so routes never
    /// thread a closed door).
    #[must_use]
    pub fn can_move_to_target(&self, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> bool {
        let from = self.nearest_cell(x, y, z);
        let to = self.nearest_cell(tx, ty, tz);
        if self.is_barred((x, y, from.2), (tx, ty, to.2)) {
            return false;
        }

        // With `AvoidObstructedPathNodes`, a cell not open on every side
        // stops the walk.
        let is_shut = |x, y, z| {
            self.avoid_obstructed_path_nodes && !self.check_nearest_nswe(x, y, z, NSWE_ALL)
        };
        self.walk_cells(from, to, is_shut)
            .is_ok_and(|(end_x, end_y, end_z)| !self.has_geo_pos(end_x, end_y) || end_z == to.2)
    }
}

/// Java `GeoUtils.computeNswe` — the direction mask of a single-cell step.
/// Callers never pass identical points (the 2D iterator always advances an
/// axis; the LOS loop skips z-only steps).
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

/// Build an all-complex synthetic region where each cell's (height, nswe)
/// comes from `f(geo_x_in_region, geo_y_in_region)`. Test/tooling helper —
/// production regions come from `Region::load`.
///
/// # Panics
///
/// Never in practice: the image built here is always a well-formed one.
pub fn synthetic_region(f: impl Fn(i32, i32) -> (i16, u8)) -> Region {
    use region::encode_cell;
    let mut img =
        Vec::with_capacity(region::REGION_BLOCKS as usize * (1 + region::BLOCK_CELLS as usize * 2));
    for bx in 0..region::REGION_BLOCKS_X {
        for by in 0..region::REGION_BLOCKS_Y {
            img.push(1u8); // complex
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

/// The wall terrain three test modules build for [`synthetic_region`]: cell
/// column x = 10 is a 200-unit wall with no exits, the approach column x = 9 is
/// walkable but cannot be stepped out of eastward, everything else is open
/// ground.
///
/// LOS ([`GeoEngine::can_see_target`]), pathfinding ([`path::find_path`]) and
/// the game-loop aggro tests each need this same obstacle, and a wall is only a
/// wall if all three agree on its shape — a stray `NSWE_EAST` in one copy turns
/// that module's "blocked" assertion into a tautology.
#[must_use]
pub fn wall_column(x: i32, _y: i32) -> (i16, u8) {
    if x == 10 {
        (200, 0) // the wall itself: 200 units high, no exits
    } else if x == 9 {
        (0, NSWE_ALL & !NSWE_EAST) // ground before it: can't step east
    } else {
        (0, NSWE_ALL)
    }
}

/// [`wall_column`] lowered to a 32-unit fence: under `MAX_SEE_OVER_HEIGHT`, so
/// LOS passes over it while movement is still blocked. Shared for the same
/// reason as `wall_column` — the "sees but cannot walk" tests are only testing
/// anything as long as every copy of the terrain keeps both halves of that.
#[must_use]
pub fn fence_column(x: i32, y: i32) -> (i16, u8) {
    match wall_column(x, y) {
        (200, nswe) => (32, nswe),
        cell => cell,
    }
}

/// [`wall_column`] pierced by an open doorway over the local cell rows in
/// `gap` — the classic walk-around case for the path search, which must find
/// the gap instead of the blocked straight line.
///
/// Callers pick the rows: the scene has to sit far from the region edges,
/// because cells outside a loaded region are fully passable (Java
/// `NullRegion`) and a wall near an edge can be legally skirted through the
/// void rather than through the gap under test.
pub fn wall_column_with_gap(gap: std::ops::Range<i32>) -> impl Fn(i32, i32) -> (i16, u8) {
    move |x, y| {
        if gap.contains(&y) {
            (0, NSWE_ALL) // the doorway: open ground straight through
        } else {
            wall_column(x, y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Region (11, 10) — the world's lowest tile — so local cell (0,0) is at
    /// geo (11*2048, 10*2048).
    pub(crate) const BASE_GEO_X: i32 = 11 * REGION_CELLS_X;
    pub(crate) const BASE_GEO_Y: i32 = 10 * REGION_CELLS_Y;

    fn engine_with(f: impl Fn(i32, i32) -> (i16, u8)) -> GeoEngine {
        let mut engine = GeoEngine::empty();
        engine.set_region(11, 10, synthetic_region(f));
        engine
    }

    /// World coords of the centre of local cell (cx, cy) of the test region.
    pub(crate) fn world(g: &GeoEngine, cx: i32, cy: i32) -> (i32, i32) {
        (
            g.get_world_x(BASE_GEO_X + cx),
            g.get_world_y(BASE_GEO_Y + cy),
        )
    }

    /// Runtime NSWE edits (admin `//geodisable*`/`//geoenable*`) layer over the
    /// immutable base region and change what `check_nearest_nswe` reports — so a
    /// disabled direction actually blocks movement.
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

        // An unedited cell still reads from the base region (no override lookup
        // false-positives).
        assert!(
            g.check_nearest_nswe(gx + 1, gy, z, NSWE_ALL),
            "neighbour cell unaffected"
        );
    }

    #[test]
    fn coordinate_transforms_round_trip() {
        let g = GeoEngine::empty();
        // Giran: 82698, 148638 → region file 22_22 (world tile 20_18 is the
        // grid origin; 82698 >> 15 = 2 tiles east, 148638 >> 15 = 4 south).
        let gx = g.get_geo_x(82698);
        let gy = g.get_geo_y(148_638);
        assert_eq!(gx / REGION_CELLS_X, 22);
        assert_eq!(gy / REGION_CELLS_Y, 22);
        // World→geo→world lands on the cell centre, within one cell (16 units).
        assert!((g.get_world_x(gx) - 82698).abs() <= 16);
        assert!((g.get_world_y(gy) - 148_638).abs() <= 16);
    }

    /// A wall column (tall, non-enterable, approach cells blocked east) must
    /// stop both sight and movement; `get_valid_location` walks up to it.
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
        // Last walkable cell before the wall is x = 9.
        let (vx, vy, vz) = g.get_valid_location(x0, y0, 0, x1, y1, 0);
        assert_eq!((vx, vy, vz), (g.get_world_x(BASE_GEO_X + 9), y0, 0));
        // Same side of the wall: everything passes.
        let (x2, y2) = world(&g, 8, 5);
        assert!(g.can_see_target(x0, y0, 0, x2, y2, 0));
        assert!(g.can_move_to_target(x0, y0, 0, x2, y2, 0));
        assert_eq!(g.get_valid_location(x0, y0, 0, x2, y2, 0), (x2, y2, 0));
    }

    /// A low fence (≤ 48 units, `MAX_SEE_OVER_HEIGHT`) can be seen over but
    /// not walked through.
    #[test]
    fn low_fence_allows_sight_but_not_movement() {
        let g = engine_with(fence_column);
        let (x0, y0) = world(&g, 5, 5);
        let (x1, y1) = world(&g, 15, 5);
        assert!(g.can_see_target(x0, y0, 0, x1, y1, 0), "48-unit see-over");
        assert!(!g.can_move_to_target(x0, y0, 0, x1, y1, 0));
    }

    // --- Parity round 12 ---

    /// Line from local cell (5, 5) to (15, 5) on a region built by `f`.
    fn east_line(g: &GeoEngine) -> ((i32, i32), (i32, i32)) {
        (world(g, 5, 5), world(g, 15, 5))
    }

    /// **A north-west step needs the west neighbour's north exit.** Java checks
    /// `(geoX, geoY - 1)` for west and `(geoX - 1, geoY)` for north; the port
    /// used to ask the northern cell twice, so a corner the western cell shuts
    /// was cut.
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

    /// **A straight walk takes no step up of more than 40.** Java's
    /// `HEIGHT_INCREASE_LIMIT` stops `canMoveToTarget` and `getValidLocation`
    /// on the cell before a 48-unit ledge even when every NSWE bit is open; a
    /// 40-unit one is climbed, and stepping down any height is fine.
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

    /// **`AvoidObstructedPathNodes` refuses a line through a half-open cell.**
    /// Column 10 can be crossed east-west but not left northwards: with the
    /// option on (the shipped default) `canMoveToTarget` says no; off, yes.
    /// `getValidLocation` never asks this question.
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

    /// **`getValidLocation` stops before a cell shut on every side.** The
    /// approach cell lets the walker step east into column 10, but nothing
    /// leaves it, so Java's `isCompletelyBlocked` keeps the mover on column 9;
    /// with pathfinding off the check is skipped and the walk ends inside it.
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
