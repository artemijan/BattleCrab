//! Java `World`'s region grid and map edges: the pure coordinate math that
//! places a position in a visibility region and keeps spawns on the map.

/// Java `World.SHIFT_BY`: world coordinates >> 11 ⇒ 2048-unit region cells
/// (16×16 regions per 32768-unit map tile).
pub const REGION_SHIFT: i32 = 11;

/// Java `World.WORLD_Z_MIN` / `WORLD_Z_MAX`: the z span the region layers cover.
pub const WORLD_Z_MIN: i32 = -16000;
pub const WORLD_Z_MAX: i32 = 16000;
/// Java `World.Z_REGION_SIZE`: each region is 2000 units tall.
pub const Z_REGION_SIZE: i32 = 2000;
/// Java `World.REGIONS_Z`: 32000 / 2000 = 16 layers.
pub const REGIONS_Z: i32 = (WORLD_Z_MAX - WORLD_Z_MIN) / Z_REGION_SIZE;

/// A world-region cell: Java `WorldRegion`'s `(_regionX, _regionY, _regionZ)`,
/// without the `OFFSET_X/Y` re-basing that only exists to index Java's fixed
/// array.
pub type RegionKey = (i32, i32, i32);

/// Java `World.calculateRegionZ`: the z layer (0..16). Below `WORLD_Z_MIN` is
/// the bottom layer and above `WORLD_Z_MAX` the top one.
///
/// J, fixed: Java maps exactly `WORLD_Z_MAX` to layer 16, one past its array,
/// and the `ArrayIndexOutOfBoundsException` disposes of the object as out of
/// bounds. The port puts z = 16000 in the top layer, as the method means.
#[must_use]
pub fn region_z(z: i32) -> i32 {
    ((z.clamp(WORLD_Z_MIN, WORLD_Z_MAX) - WORLD_Z_MIN) / Z_REGION_SIZE).min(REGIONS_Z - 1)
}

/// The region cell a world position falls in (Java `World.getRegion`).
#[must_use]
pub fn region_of(x: i32, y: i32, z: i32) -> RegionKey {
    (x >> REGION_SHIFT, y >> REGION_SHIFT, region_z(z))
}

/// `World.TILE_X_MIN..TILE_X_MAX` / `TILE_Y_MIN..TILE_Y_MAX` — the region
/// filename ranges scanned at load.
pub const TILE_X_MIN: i32 = 11;
pub const TILE_X_MAX: i32 = 28;
pub const TILE_Y_MIN: i32 = 10;
pub const TILE_Y_MAX: i32 = 26;

/// Java `World.TILE_SIZE`: one geodata map tile is 32768 units square.
const TILE_SIZE: i32 = 32768;
/// Java `World.TILE_ZERO_COORD_X` / `TILE_ZERO_COORD_Y`: the tile holding (0, 0).
const TILE_ZERO_COORD_X: i32 = 20;
const TILE_ZERO_COORD_Y: i32 = 18;
/// Java `World.WORLD_X_MIN` .. `WORLD_Y_MAX`: the map's edges, from the tile
/// range the geodata covers.
pub const WORLD_X_MIN: i32 = (TILE_X_MIN - TILE_ZERO_COORD_X) * TILE_SIZE;
pub const WORLD_Y_MIN: i32 = (TILE_Y_MIN - TILE_ZERO_COORD_Y) * TILE_SIZE;
pub const WORLD_X_MAX: i32 = (TILE_X_MAX - TILE_ZERO_COORD_X + 1) * TILE_SIZE;
pub const WORLD_Y_MAX: i32 = (TILE_Y_MAX - TILE_ZERO_COORD_Y + 1) * TILE_SIZE;
/// Java `World.OFFSET_X/Y` and `REGIONS_X/Y`: Java's region array spans
/// `0..=REGIONS_X` by `0..=REGIONS_Y` after shifting a cell by the offset.
pub const REGION_OFFSET_X: i32 = (WORLD_X_MIN >> REGION_SHIFT).abs();
pub const REGION_OFFSET_Y: i32 = (WORLD_Y_MIN >> REGION_SHIFT).abs();
pub const REGIONS_X: i32 = (WORLD_X_MAX >> REGION_SHIFT) + REGION_OFFSET_X;
pub const REGIONS_Y: i32 = (WORLD_Y_MAX >> REGION_SHIFT) + REGION_OFFSET_Y;

/// Whether an x/y position has a region in Java's `_worldRegions` array:
/// `World.getRegion(WorldObject)` indexes `[(x >> 11) + OFFSET_X][(y >> 11) +
/// OFFSET_Y]`, and outside it the `ArrayIndexOutOfBoundsException` ends in
/// `disposeOutOfBoundsObject`. The port's region keys are unbounded, so this
/// is the test that stands in for the exception. The z layer is always in
/// range (`region_z` clamps).
#[must_use]
pub fn on_region_grid(x: i32, y: i32) -> bool {
    (0..=REGIONS_X).contains(&((x >> REGION_SHIFT) + REGION_OFFSET_X))
        && (0..=REGIONS_Y).contains(&((y >> REGION_SHIFT) + REGION_OFFSET_Y))
}

/// Java `WorldObject.spawnMe(x, y, z)` / `setXYZInvisible`: a spawn point past
/// a map edge is pulled 5000 units back inside it, each axis on its own.
#[must_use]
pub fn pull_inside_world(x: i32, y: i32) -> (i32, i32) {
    let mut x = x;
    if x > WORLD_X_MAX {
        x = WORLD_X_MAX - 5000;
    }
    if x < WORLD_X_MIN {
        x = WORLD_X_MIN + 5000;
    }
    let mut y = y;
    if y > WORLD_Y_MAX {
        y = WORLD_Y_MAX - 5000;
    }
    if y < WORLD_Y_MIN {
        y = WORLD_Y_MIN + 5000;
    }
    (x, y)
}

/// Whether `b` lies in `a`'s 3×3×3×3 surrounding-region block (Java
/// `WorldRegion.isSurroundingRegion`, built from ±1 on x, y and z) — the
/// visibility rule every knownlist query and broadcast is scoped by.
/// Symmetric.
#[must_use]
pub fn regions_adjacent(a: RegionKey, b: RegionKey) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1 && (a.2 - b.2).abs() <= 1
}
