//! `AdminRegions` — `//region` draws the GM's surrounding world regions as
//! boxes; any of its commands containing `clear` erases the drawing.
//!
//! Java quirks kept:
//! - `clear` is a `contains` on the whole command, arguments included.
//! - The boxes are Java's 3D regions: 2048 × 2048 cells, 2000-unit Z
//!   layers, the clipped 3×3×3×3 block (see [`crate::world::surrounding_regions`]),
//!   the GM's own region orange and the rest green; out of the region grid
//!   nothing is sent.

use crate::game_loop::helpers::send_to_client;
use crate::network::server_packets as sp;
use crate::world::{self, World};

const ORANGE: u32 = 0xFFC800;
const GREEN: u32 = 0x00FF00;
const BLACK: u32 = 0x000000;

pub(super) fn admin_regions(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, gm) else {
        return;
    };
    let (px, py) = (pos.x, pos.y);
    if full.contains("clear") {
        let at = (px, py, -16000);
        send_to_client(
            world,
            client_id,
            sp::ex_server_primitive("DebugRegion", px, py, -16000, &[(BLACK, at, at)]),
        );
        return;
    }
    let Some(region) = world::world_region(pos.x, pos.y, pos.z) else {
        return;
    };
    let mut lines = Vec::new();
    for wr in world::surrounding_regions(region) {
        let (rx, ry, rz) = wr;
        let min_x = (rx - world::OFFSET_X) << world::REGION_SHIFT;
        let max_x = min_x + (1 << world::REGION_SHIFT);
        let min_y = (ry - world::OFFSET_Y) << world::REGION_SHIFT;
        let max_y = min_y + (1 << world::REGION_SHIFT);
        let min_z = world::WORLD_Z_MIN + rz * world::Z_REGION_SIZE;
        let max_z = min_z + world::Z_REGION_SIZE;
        let c = if wr == region { ORANGE } else { GREEN };
        for z in [min_z, max_z] {
            lines.push((c, (min_x, min_y, z), (max_x, min_y, z)));
            lines.push((c, (max_x, min_y, z), (max_x, max_y, z)));
            lines.push((c, (max_x, max_y, z), (min_x, max_y, z)));
            lines.push((c, (min_x, max_y, z), (min_x, min_y, z)));
        }
        for (x, y) in [
            (min_x, min_y),
            (max_x, min_y),
            (max_x, max_y),
            (min_x, max_y),
        ] {
            lines.push((c, (x, y, min_z), (x, y, max_z)));
        }
    }
    send_to_client(
        world,
        client_id,
        sp::ex_server_primitive("DebugRegion", px, py, -16000, &lines),
    );
}
