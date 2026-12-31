//! The panels are drawn from the GM's heading, so "north" on screen is the way
//! they face. Edits live in an override map over the mmap'd region files;
//! `//geosave` folds them back.

use crate::game_loop::community_board::util::read_html;
use crate::game_loop::helpers::nth_arg;
use crate::game_loop::space::position::maybe_position;
use std::path::Path;

use crate::game_loop::community_board::send_cb_html;
use crate::game_loop::world::World;
use network::server_packets;

use super::send_message;

/// 0 = north, 1 = east, 2 = south, 3 = west.
fn player_direction(heading: i32) -> u8 {
    match heading {
        h if !(8192..=57344).contains(&h) => 0,
        h if h < 24576 => 1,
        h if h < 40960 => 2,
        _ => 3,
    }
}

fn compass(direction: u8) -> [&'static str; 4] {
    match direction {
        0 => ["N", "E", "S", "W"],
        1 => ["E", "S", "W", "N"],
        2 => ["S", "W", "N", "E"],
        _ => ["W", "N", "E", "S"],
    }
}

fn rotate(direction: u8, dx: i32, dy: i32) -> (i32, i32) {
    match direction {
        0 => (dx, dy),
        1 => (dy, -dx),
        2 => (-dx, -dy),
        _ => (-dy, dx),
    }
}

const PASSABLE_BG: &str = "L2UI_CH3.minibar_food";
const BLOCKED_BG: &str = "L2UI_CH3.minibar_arrow";

fn open_panel(
    world: &World,
    client_id: u32,
    object_id: i32,
    file: &str,
) -> Option<(data::model::components::space::Position, String)> {
    let pos = maybe_position(world, object_id)?;
    let path = format!("data/html/admin/{file}");
    let content = read_html(world, client_id, &path);
    if content.is_none() {
        send_message(world, client_id, &format!("Missing {path}."));
    }
    Some((pos, content?))
}

pub(super) fn admin_geoedit(world: &mut World, client_id: u32, object_id: i32) {
    const GEO_RADIUS: i32 = 9;

    let Some((pos, mut content)) = open_panel(world, client_id, object_id, "geoedit.htm") else {
        return;
    };
    let direction = player_direction(pos.heading);
    for (token, letter) in ["%N%", "%E%", "%S%", "%W%"].iter().zip(compass(direction)) {
        content = content.replace(token, letter);
    }

    let geo = &world.geo;
    let (gx0, gy0) = (geo.get_geo_x(pos.x), geo.get_geo_y(pos.y));
    for dx in -GEO_RADIUS..=GEO_RADIUS {
        for dy in -GEO_RADIUS..=GEO_RADIUS {
            let (tdx, tdy) = rotate(direction, dx, dy);
            let (gx, gy) = (gx0 + dx, gy0 + dy);
            content = content.replace(&format!("xy_{tdx}_{tdy}"), &format!("{gx} {gy}"));
            let z = geo.get_nearest_z(gx, gy, pos.z);
            let open = geo.check_nearest_nswe(gx, gy, z, geo::NSWE_ALL);
            content = content.replace(
                &format!("bg_{tdx}_{tdy}"),
                if open { PASSABLE_BG } else { BLOCKED_BG },
            );
        }
    }
    send_cb_html(world, client_id, &content);
}

pub(super) fn admin_ge(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        admin_geoedit(world, client_id, object_id);
        return;
    }
    let (Some(gx), Some(gy)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1)) else {
        return;
    };
    let Some((pos, mut content)) = open_panel(world, client_id, object_id, "geoedit_cell.htm")
    else {
        return;
    };

    let direction = player_direction(pos.heading);
    if direction == 0 {
        content = content.replace('%', "");
    } else {
        let letters = compass(direction);
        for (token, letter) in ["%N%", "%E%", "%S%", "%W%"].iter().zip(letters) {
            content = content.replace(token, letter);
        }
        // Each replacement writes a `%`-less name, so later passes cannot match
        // it again.
        let rotated = match direction {
            1 => ["e", "s", "w", "n"],
            2 => ["s", "w", "n", "e"],
            _ => ["w", "n", "e", "s"],
        };
        for (slot, target) in ["n", "e", "s", "w"].iter().zip(rotated) {
            content = content.replace(&format!("%bg_{slot}%"), &format!("bg_{target}"));
            content = content.replace(&format!("%cmd_{slot}%"), &format!("cmd_{target}"));
        }
    }

    let z = world.geo.get_nearest_z(gx, gy, pos.z);
    for (slot, bit, enable, disable) in [
        ("n", geo::NSWE_NORTH, "en", "dn"),
        ("e", geo::NSWE_EAST, "ee", "de"),
        ("s", geo::NSWE_SOUTH, "es", "ds"),
        ("w", geo::NSWE_WEST, "ew", "dw"),
    ] {
        let open = world.geo.check_nearest_nswe(gx, gy, z, bit);
        let (bg, cmd) = if open {
            (PASSABLE_BG, disable)
        } else {
            (BLOCKED_BG, enable)
        };
        content = content.replace(&format!("bg_{slot}"), bg);
        content = content.replace(&format!("cmd_{slot}"), &format!("{cmd} {gx} {gy}"));
    }
    send_cb_html(world, client_id, &content);
}

pub(super) fn admin_geo_nswe(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    nswe: u8,
    enable: bool,
    args: &[&str],
    reopen_panel: bool,
) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let coord = |i: usize, own: i32| match args.get(i) {
        None => Some(own),
        Some(t) => t.parse::<i32>().ok(),
    };
    let (Some(gx), Some(gy)) = (
        coord(0, world.geo.get_geo_x(pos.x)),
        coord(1, world.geo.get_geo_y(pos.y)),
    ) else {
        return;
    };
    if !world.geo.has_geo_pos(gx, gy) {
        send_message(world, client_id, "There is no geodata at this position.");
        return;
    }
    if enable {
        world.geo.set_nearest_nswe(gx, gy, pos.z, nswe);
    } else {
        world.geo.unset_nearest_nswe(gx, gy, pos.z, nswe);
    }
    if reopen_panel {
        admin_ge(
            world,
            client_id,
            object_id,
            &[&gx.to_string(), &gy.to_string()],
        );
    }
}

fn geoedit_dir(world: &World, client_id: u32) -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(&world.geoedit_path);
    if std::fs::create_dir_all(&dir).is_err() {
        send_message(world, client_id, "Could not create output directory.");
        return None;
    }
    Some(dir)
}

pub(super) fn admin_geosave(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let Some(dir) = geoedit_dir(world, client_id) else {
        return;
    };
    let ((tx, ty), ..) = world.geo.geomap_tile(pos.x, pos.y);
    let message = save_one(&world.geo, tx, ty, &dir);
    send_message(world, client_id, &message);
}

fn save_one(geo: &geo::GeoEngine, tile_x: i32, tile_y: i32, dir: &Path) -> String {
    let name = format!("{tile_x}_{tile_y}.l2j");
    match geo.save_region(tile_x, tile_y, dir) {
        None => format!("Could not find region: {tile_x}_{tile_y}"),
        Some(true) => format!("Saved region {tile_x}_{tile_y} at {name}"),
        Some(false) => format!("Could not save region {tile_x}_{tile_y}"),
    }
}

/// Runs on a worker thread: the geodata is about 1.4 GB and would stall the
/// game loop.
pub(super) fn admin_geosaveall(world: &mut World, client_id: u32) {
    let Some(dir) = geoedit_dir(world, client_id) else {
        return;
    };
    let Some(out) = world
        .clients
        .get(&client_id)
        .map(super::super::session::ClientSession::outbound)
    else {
        return;
    };
    let geo = world.geo.clone();
    let tiles = geo.loaded_tiles();
    std::thread::spawn(move || {
        let say = |text: String| {
            out.send(bytes::Bytes::from(server_packets::system_message_with(
                server_packets::sm_ids::S1_2,
                &[server_packets::SmParam::Text(text)],
            )));
        };
        let mut count = 0;
        for (tile_x, tile_y) in tiles {
            let message = save_one(&geo, tile_x, tile_y, &dir);
            if message.starts_with("Saved") {
                count += 1;
            }
            say(message);
        }
        say(format!("Saved {count} regions."));
    });
}
