pub const REGION_SHIFT: i32 = 11;

pub const WORLD_Z_MIN: i32 = -16000;
pub const WORLD_Z_MAX: i32 = 16000;
pub const Z_REGION_SIZE: i32 = 2000;
pub const REGIONS_Z: i32 = (WORLD_Z_MAX - WORLD_Z_MIN) / Z_REGION_SIZE;

pub type RegionKey = (i32, i32, i32);

#[must_use]
pub fn region_z(z: i32) -> i32 {
    ((z.clamp(WORLD_Z_MIN, WORLD_Z_MAX) - WORLD_Z_MIN) / Z_REGION_SIZE).min(REGIONS_Z - 1)
}

#[must_use]
pub fn region_of(x: i32, y: i32, z: i32) -> RegionKey {
    (x >> REGION_SHIFT, y >> REGION_SHIFT, region_z(z))
}

pub const TILE_X_MIN: i32 = 11;
pub const TILE_X_MAX: i32 = 28;
pub const TILE_Y_MIN: i32 = 10;
pub const TILE_Y_MAX: i32 = 26;

const TILE_SIZE: i32 = 32768;
const TILE_ZERO_COORD_X: i32 = 20;
const TILE_ZERO_COORD_Y: i32 = 18;
pub const WORLD_X_MIN: i32 = (TILE_X_MIN - TILE_ZERO_COORD_X) * TILE_SIZE;
pub const WORLD_Y_MIN: i32 = (TILE_Y_MIN - TILE_ZERO_COORD_Y) * TILE_SIZE;
pub const WORLD_X_MAX: i32 = (TILE_X_MAX - TILE_ZERO_COORD_X + 1) * TILE_SIZE;
pub const WORLD_Y_MAX: i32 = (TILE_Y_MAX - TILE_ZERO_COORD_Y + 1) * TILE_SIZE;
pub const REGION_OFFSET_X: i32 = (WORLD_X_MIN >> REGION_SHIFT).abs();
pub const REGION_OFFSET_Y: i32 = (WORLD_Y_MIN >> REGION_SHIFT).abs();
pub const REGIONS_X: i32 = (WORLD_X_MAX >> REGION_SHIFT) + REGION_OFFSET_X;
pub const REGIONS_Y: i32 = (WORLD_Y_MAX >> REGION_SHIFT) + REGION_OFFSET_Y;

#[must_use]
pub fn on_region_grid(x: i32, y: i32) -> bool {
    (0..=REGIONS_X).contains(&((x >> REGION_SHIFT) + REGION_OFFSET_X))
        && (0..=REGIONS_Y).contains(&((y >> REGION_SHIFT) + REGION_OFFSET_Y))
}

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

#[must_use]
pub fn regions_adjacent(a: RegionKey, b: RegionKey) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1 && (a.2 - b.2).abs() <= 1
}
