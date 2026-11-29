//! `AdminGeodata`, ported against Java: one chain over the command
//! ([`admin_geodata`]), the read-only queries (`//geo_pos`, `//geo_can_see`,
//! `//geomap`, `//geocell`), the community-board cell panels (`//geoedit`,
//! `//ge`), the NSWE edits their buttons fire (`//geoenable*`/
//! `//geodisable*` and the `//en`/`//dn`/… aliases), `//geomap_reload` and
//! the region export (`//geosave`, `//geosaveall`).
//!
//! The panels are drawn from the GM's heading, so "north" on screen is always
//! the direction they face: `//geoedit` rotates a 19×19 button grid of geo
//! cells, `//ge <geoX> <geoY>` rotates the four-arrow editor for one cell.
//! Every button routes back through the short alias with explicit cell coords.
//!
//! Edits live in the engine's override map (the region files stay mmap'd
//! read-only, unlike Java's mutable block objects); `//geosave` folds them
//! back into the on-disk format — see [`geo::region::Region::write_to`].
//!
//! Java's quirks, kept as written:
//!
//! - **`//geo_spawn_pos` is `//geo_pos`**: both report `getHeight`.
//! - **`//geo_can_move` tests line of sight**, not movement, and answers
//!   "Can move beeline." / "Can not move beeline!".
//! - **`//geodisablenorth` and `//dn` default their geoX to `getGeoY(getX())`**,
//!   a cell far from the GM, where every other edit uses `getGeoX`.
//! - **The edits read `geoX` and `geoY` one at a time**: one number is geoX
//!   with the GM's own geoY. A bad number is the handler's
//!   `NumberFormatException` line. The long forms edit silently; only the
//!   short aliases (no "geo" in the command) re-open `//ge` on the cell.
//! - **`//ge` with one number is a `NoSuchElementException`**, and a missing
//!   panel html is a `NullPointerException`, both as the handler's line.
//! - **`//geosaveall` walks tiles x 10–28, y 10–27**: Java starts its world x
//!   one tile west of `TILE_X_MIN` and its y on `TILE_Y_MIN`, so the sweep is
//!   shifted one tile against the loaded range. The port writes the files on
//!   a worker thread (the dist geodata is about 1.4 GB) and sends Java's lines
//!   as each file lands.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{instance_of, send_sm_bare_to_client};
use crate::game_loop::space::position::maybe_position;
use std::path::Path;

use crate::game_loop::community_board::send_cb_html;
use crate::geo;
use crate::network::server_packets;
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::send_sys_message;

/// Java `AdminGeodata.getPlayerDirection`: 0 = north, 1 = east, 2 = south,
/// 3 = west, from the GM's heading.
fn player_direction(heading: i32) -> u8 {
    match heading {
        h if !(8192..=57344).contains(&h) => 0,
        h if h < 24576 => 1,
        h if h < 40960 => 2,
        _ => 3,
    }
}

/// Java's `%N%/%E%/%S%/%W%` rotation: the compass letter to print in each
/// screen slot for a GM facing `direction`.
fn compass(direction: u8) -> [&'static str; 4] {
    match direction {
        0 => ["N", "E", "S", "W"],
        1 => ["E", "S", "W", "N"],
        2 => ["S", "W", "N", "E"],
        _ => ["W", "N", "E", "S"],
    }
}

/// Java's per-direction `(translatedDx, translatedDy)` mapping: which screen
/// offset a world-cell offset appears at.
fn rotate(direction: u8, dx: i32, dy: i32) -> (i32, i32) {
    match direction {
        0 => (dx, dy),
        1 => (dy, -dx),
        2 => (-dx, -dy),
        _ => (-dy, dx),
    }
}

/// The NPE a `null` `getHtm` result throws at its first `replace`.
const CONTENT_NPE: &str = "java.lang.NullPointerException: Cannot invoke \"String.replace(java.lang.CharSequence, java.lang.CharSequence)\" because \"content\" is null";

/// `AdminGeodata.onCommand`: `StringTokenizer(command, " ")`, then a switch on
/// the first token, lowercased.
pub(super) fn admin_geodata(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let actual = st.next().unwrap_or("");
    let Some(pos) = maybe_position(world, gm) else {
        return;
    };
    let geo = world.geo.clone();
    match actual.to_lowercase().as_str() {
        "admin_geo_pos" | "admin_geo_spawn_pos" => {
            let (gx, gy) = (geo.get_geo_x(pos.x), geo.get_geo_y(pos.y));
            let text = if geo.has_geo_pos(gx, gy) {
                format!(
                    "WorldX: {}, WorldY: {}, WorldZ: {}, GeoX: {gx}, GeoY: {gy}, GeoZ: {}",
                    pos.x,
                    pos.y,
                    pos.z,
                    geo.get_height(pos.x, pos.y, pos.z)
                )
            } else {
                "There is no geodata at this position.".to_string()
            };
            send_sys_message(world, client_id, &text);
        }
        cmd @ ("admin_geo_can_move" | "admin_geo_can_see") => {
            let Some(t) = target::current(world, gm) else {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            };
            let sees = can_see_object(world, gm, t);
            match (cmd, sees) {
                ("admin_geo_can_move", true) => {
                    send_sys_message(world, client_id, "Can move beeline.");
                }
                ("admin_geo_can_move", false) => {
                    send_sys_message(world, client_id, "Can not move beeline!");
                }
                (_, true) => send_sys_message(world, client_id, "Can see target."),
                (_, false) => send_sm_bare_to_client(world, client_id, sm_ids::CANNOT_SEE_TARGET),
            }
        }
        "admin_geogrid" => {
            let rest: Vec<&str> = st.collect();
            super::debug_draw::admin_geogrid(world, client_id, gm, &rest);
        }
        "admin_geomap" => {
            let ((tx, ty), (min_x, min_y), (max_x, max_y)) = geo.geomap_tile(pos.x, pos.y);
            send_sys_message(
                world,
                client_id,
                &format!("GeoMap: {tx}_{ty} ({min_x},{min_y} to {max_x},{max_y})"),
            );
        }
        "admin_geomap_reload" => {
            let (x, y) = match st.next() {
                Some(t) => {
                    let mut split = t.split('_');
                    match (
                        split.next().and_then(|v| v.parse::<i32>().ok()),
                        split.next().and_then(|v| v.parse::<i32>().ok()),
                    ) {
                        (Some(x), Some(y)) => (x, y),
                        _ => {
                            send_sys_message(
                                world,
                                client_id,
                                "Could not parse geomap_reload command parameters.",
                            );
                            return;
                        }
                    }
                }
                None => geo.geomap_tile(pos.x, pos.y).0,
            };
            let text = if geo.reload_region(x, y) {
                format!("GeoMap: {x}_{y} reloaded successfully.")
            } else {
                format!("Failed to reload GeoMap: {x}_{y}")
            };
            send_sys_message(world, client_id, &text);
        }
        "admin_geocell" => {
            let (gx, gy) = (geo.get_geo_x(pos.x), geo.get_geo_y(pos.y));
            let gz = geo.get_nearest_z(gx, gy, pos.z);
            let (wx, wy) = (geo.get_world_x(gx), geo.get_world_y(gy));
            send_sys_message(
                world,
                client_id,
                &format!("GeoCell: {gx}, {gy}. XYZ ({wx}, {wy}, {gz})"),
            );
        }
        "admin_geosave" => admin_geosave(world, client_id, gm),
        "admin_geosaveall" => admin_geosaveall(world, client_id),
        cmd @ ("admin_geoenablenorth"
        | "admin_en"
        | "admin_geodisablenorth"
        | "admin_dn"
        | "admin_geoenablesouth"
        | "admin_es"
        | "admin_geodisablesouth"
        | "admin_ds"
        | "admin_geoenableeast"
        | "admin_ee"
        | "admin_geodisableeast"
        | "admin_de"
        | "admin_geoenablewest"
        | "admin_ew"
        | "admin_geodisablewest"
        | "admin_dw") => {
            let (nswe, enable) = match cmd {
                "admin_geoenablenorth" | "admin_en" => (geo::NSWE_NORTH, true),
                "admin_geodisablenorth" | "admin_dn" => (geo::NSWE_NORTH, false),
                "admin_geoenablesouth" | "admin_es" => (geo::NSWE_SOUTH, true),
                "admin_geodisablesouth" | "admin_ds" => (geo::NSWE_SOUTH, false),
                "admin_geoenableeast" | "admin_ee" => (geo::NSWE_EAST, true),
                "admin_geodisableeast" | "admin_de" => (geo::NSWE_EAST, false),
                "admin_geoenablewest" | "admin_ew" => (geo::NSWE_WEST, true),
                _ => (geo::NSWE_WEST, false),
            };
            let default_x = if nswe == geo::NSWE_NORTH && !enable {
                geo.get_geo_y(pos.x)
            } else {
                geo.get_geo_x(pos.x)
            };
            let mut next = |default: i32| match st.next() {
                None => Ok(default),
                Some(t) => t.parse::<i32>().map_err(|_| t),
            };
            let gx = match next(default_x) {
                Ok(v) => v,
                Err(t) => return super::handler_nfe(world, client_id, full, t),
            };
            let gy = match next(geo.get_geo_y(pos.y)) {
                Ok(v) => v,
                Err(t) => return super::handler_nfe(world, client_id, full, t),
            };
            if !geo.has_geo_pos(gx, gy) {
                send_sys_message(world, client_id, "There is no geodata at this position.");
                return;
            }
            if enable {
                geo.set_nearest_nswe(gx, gy, pos.z, nswe);
            } else {
                geo.unset_nearest_nswe(gx, gy, pos.z, nswe);
            }
            if !actual.contains("geo") {
                admin_geodata(world, client_id, gm, &format!("admin_ge {gx} {gy}"));
            }
        }
        "admin_geoedit" => geoedit(world, client_id, full, &pos),
        "admin_ge" => {
            let Some(first) = st.next() else {
                admin_geodata(world, client_id, gm, "admin_geoedit");
                return;
            };
            cell_panel(world, client_id, full, &pos, first, st.next());
        }
        _ => {}
    }
}

/// `GeoEngine.canSeeTarget(WorldObject, WorldObject)`: a door or an
/// artefact is always seen; otherwise both in one instance and the line
/// clear.
fn can_see_object(world: &World, from: i32, target: i32) -> bool {
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target)
        || crate::game_loop::skills::cast::is_artefact(world, target)
    {
        return true;
    }
    let (Some(a), Some(b)) = (maybe_position(world, from), maybe_position(world, target)) else {
        return false;
    };
    instance_of(world, from) == instance_of(world, target)
        && world.geo.can_see_target(a.x, a.y, a.z, b.x, b.y, b.z)
}

const PASSABLE_BG: &str = "L2UI_CH3.minibar_food";
const BLOCKED_BG: &str = "L2UI_CH3.minibar_arrow";

fn read_admin_htm(world: &World, client_id: u32, name: &str) -> Option<String> {
    crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/admin/{name}", world.data.root),
    )
}

/// `//geoedit` — the 19×19 cell grid (Java's `geoRadius = 9`), each button a
/// `//ge <geoX> <geoY>` into the single-cell editor, each background telling
/// whether that cell is open in all four directions.
fn geoedit(
    world: &mut World,
    client_id: u32,
    full: &str,
    pos: &crate::model::components::space::Position,
) {
    let Some(mut content) = read_admin_htm(world, client_id, "geoedit.htm") else {
        super::handler_exception(world, client_id, full, CONTENT_NPE);
        return;
    };
    let direction = player_direction(pos.heading);
    for (token, letter) in ["%N%", "%E%", "%S%", "%W%"].iter().zip(compass(direction)) {
        content = content.replace(token, letter);
    }

    const GEO_RADIUS: i32 = 9;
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

/// `//ge <geoX> <geoY>` — the single-cell editor: four buttons, one per
/// direction, green when the cell may be exited that way (the button then
/// *disables* it) and red when it may not (the button enables it).
fn cell_panel(
    world: &mut World,
    client_id: u32,
    full: &str,
    pos: &crate::model::components::space::Position,
    first: &str,
    second: Option<&str>,
) {
    let Some(mut content) = read_admin_htm(world, client_id, "geoedit_cell.htm") else {
        super::handler_exception(world, client_id, full, CONTENT_NPE);
        return;
    };

    // Java rotates the four `%bg_*%`/`%cmd_*%` slots with the heading, so the
    // button the GM sees "north" of the cell edits the cell's north side as
    // they face it. North needs no mapping — it just drops every `%`.
    let direction = player_direction(pos.heading);
    if direction == 0 {
        content = content.replace('%', "");
    } else {
        let letters = compass(direction);
        for (token, letter) in ["%N%", "%E%", "%S%", "%W%"].iter().zip(letters) {
            content = content.replace(token, letter);
        }
        // Same rotation over the slot names: N takes E's slot for a GM facing
        // east, and so on. Each replacement writes a `%`-less name, so later
        // passes cannot re-match what an earlier one produced.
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

    let gx = match first.parse::<i32>() {
        Ok(v) => v,
        Err(_) => return super::handler_nfe(world, client_id, full, first),
    };
    let gy = match second.map(|t| (t, t.parse::<i32>())) {
        None => {
            return super::handler_exception(
                world,
                client_id,
                full,
                "java.util.NoSuchElementException",
            );
        }
        Some((_, Ok(v))) => v,
        Some((t, Err(_))) => return super::handler_nfe(world, client_id, full, t),
    };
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

// ---------------------------------------------------------------------------
// Region export (`Region.saveToFile`)
// ---------------------------------------------------------------------------

/// Java creates `Config.GEOEDIT_PATH` up front and bails out of the command if
/// it cannot.
fn geoedit_dir(world: &World, client_id: u32) -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(&world.geoedit_path);
    if std::fs::create_dir_all(&dir).is_err() {
        send_sys_message(world, client_id, "Could not create output directory.");
        return None;
    }
    Some(dir)
}

/// `//geosave` — write the region the GM is standing in, runtime NSWE edits
/// folded into the cells they changed.
fn admin_geosave(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let Some(dir) = geoedit_dir(world, client_id) else {
        return;
    };
    let ((tx, ty), ..) = world.geo.geomap_tile(pos.x, pos.y);
    let message = save_one(&world.geo, tx, ty, &dir);
    send_sys_message(world, client_id, &message);
}

/// One tile's save plus the line Java reports for it.
fn save_one(geo: &geo::GeoEngine, tile_x: i32, tile_y: i32, dir: &Path) -> String {
    let name = format!("{tile_x}_{tile_y}.l2j");
    match geo.save_region(tile_x, tile_y, dir) {
        None => format!("Could not find region: {tile_x}_{tile_y}"),
        Some(true) => format!("Saved region {tile_x}_{tile_y} at {name}"),
        Some(false) => format!("Could not save region {tile_x}_{tile_y}"),
    }
}

/// `//geosaveall` — every region in Java's sweep that has geodata, x-major,
/// on a worker thread (see the module doc).
fn admin_geosaveall(world: &mut World, client_id: u32) {
    let Some(dir) = geoedit_dir(world, client_id) else {
        return;
    };
    let Some(out) = world.clients.get(&client_id).map(|cs| cs.outbound()) else {
        return;
    };
    let geo = world.geo.clone();
    let tiles: Vec<(i32, i32)> = geo
        .loaded_tiles()
        .into_iter()
        .filter(|&(x, y)| {
            ((geo::TILE_X_MIN - 1)..=geo::TILE_X_MAX).contains(&x)
                && (geo::TILE_Y_MIN..=(geo::TILE_Y_MAX + 1)).contains(&y)
        })
        .collect();
    std::thread::spawn(move || {
        let say = |text: String| {
            out.send(bytes::Bytes::from(server_packets::system_message_with(
                server_packets::sm_ids::S1_TEXT,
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
