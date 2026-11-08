//! `AdminZoneBuild` + `ZoneBuildManager` — the zone builder: with the draw
//! mode on, each ground click records a point; the page lists them, and the
//! confirmed save writes a `ScriptZone` `NPoly` file.
//!
//! Java quirks kept:
//! - `//zone_build` and `//zone_build_save` are `equals`; anything after
//!   them does nothing. `//zone_build_delete` with a missing or non-digit
//!   index does nothing either; an index past `int` is the uncaught
//!   `NumberFormatException`.
//! - Deleting down to one point clears the whole list.
//! - The drawings go out ten segments a packet, named `ZoneBuilder1`, … ;
//!   after a delete the shorter redraw leaves the old higher-numbered
//!   packets on the client. The clear sends one green point at
//!   `(0, 0, -32768)` per packet name.
//! - The file is `data/zones/<name>-<millis>.xml`, `minZ`/`maxZ` the first
//!   point's z ∓ 1000; a write failure is "Failed to save zone: " and the
//!   exception message (`<file> (<reason>)`).
//! - Java's map is per `Player` object, so the points do not survive a
//!   relog; here they are a component on the character.

use super::send_message;
use crate::enums::AdminTeleportType;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::components::player::{ZoneBuildPoints, ZoneSavePending};
use crate::network::server_packets::{self as sp, PrimitivePoint};
use crate::world::World;

const RED: u32 = 0xFF0000;
const GREEN: u32 = 0x00FF00;

pub(super) fn admin_zone_build(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let command = full.split(' ').next().unwrap_or_default();
    match command {
        "admin_zone_build" if full == "admin_zone_build" => send_html(world, client_id, gm),
        "admin_zone_build_toggle" => {
            let on = tele_mode(world, gm) == AdminTeleportType::ZonePoint;
            let (mode, text) = if on {
                (
                    AdminTeleportType::Normal,
                    "Draw zone disabled. You can move.",
                )
            } else {
                (
                    AdminTeleportType::ZonePoint,
                    "Draw zone active. Click on point to record.",
                )
            };
            if let Some(p) = world.objects.get_component_mut::<Player>(&gm) {
                p.tele_mode = mode;
            }
            send_message(world, client_id, text);
            send_html(world, client_id, gm);
        }
        "admin_zone_build_clear" => {
            clear_zone(world, client_id, gm);
            send_html(world, client_id, gm);
        }
        "admin_zone_build_delete" => {
            let Some(token) = full.split_whitespace().nth(1) else {
                return;
            };
            if !commons::util::is_numeric(token) {
                return;
            }
            let Ok(entry) = token.parse::<i32>() else {
                super::handler_nfe(world, client_id, full, token);
                return;
            };
            delete_entry(world, client_id, gm, entry);
            send_html(world, client_id, gm);
        }
        "admin_zone_build_save" if full == "admin_zone_build_save" => {
            world.objects.add_components(&gm, ZoneSavePending);
            send_to_client(
                world,
                client_id,
                sp::confirm_dlg_text("Do you wish to save the zone?"),
            );
        }
        _ => {}
    }
}

fn tele_mode(world: &World, oid: i32) -> AdminTeleportType {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(AdminTeleportType::Normal, |p| p.tele_mode)
}

fn points(world: &World, oid: i32) -> Vec<(i32, i32, i32)> {
    world
        .objects
        .get_component::<ZoneBuildPoints>(&oid)
        .map(|z| z.0.clone())
        .unwrap_or_default()
}

/// `sendHtml`.
fn send_html(world: &World, client_id: u32, gm: i32) {
    let movement = if tele_mode(world, gm) == AdminTeleportType::ZonePoint {
        "Disable Draw"
    } else {
        "Enable Draw"
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "zone_builder.htm",
        &[
            ("paths", paths_for_html(&points(world, gm))),
            ("movement", movement.to_string()),
        ],
    );
}

/// `getPathsForHtml`.
fn paths_for_html(locations: &[(i32, i32, i32)]) -> String {
    if locations.is_empty() {
        return String::new();
    }
    let mut sb = String::from("<table width=300>");
    for (i, (x, y, z)) in locations.iter().enumerate() {
        sb.push_str(&format!(
            "<tr><td width=20>{i}</td><td width=120>X: {x} Y: {y} Z: {z}</td><td width=80>\
             <button value=\"Delete\" action=\"bypass -h admin_zone_build_delete {i}\" width=65 height=21 \
             back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr>"
        ));
    }
    sb.push_str("</table>");
    sb
}

/// `addPoint`, from a click in the draw mode.
pub(crate) fn add_point(world: &mut World, client_id: u32, gm: i32, (x, y, z): (i32, i32, i32)) {
    let mut list = points(world, gm);
    list.push((x, y, z));
    world.objects.add_components(&gm, ZoneBuildPoints(list));
    send_message(
        world,
        client_id,
        &format!("Point saved [Location] X: {x} Y: {y} Z: {z} Heading: 0"),
    );
    display_zones(world, client_id, gm);
    super::use_admin_command(world, client_id, "admin_zone_build", false);
}

/// `displayZones`.
fn display_zones(world: &World, client_id: u32, gm: i32) {
    let locations = points(world, gm);
    let Some(&first) = locations.first() else {
        return;
    };
    let mut count = 1;
    let mut center = (first.0, first.1, 65535 + first.2);
    let mut names = vec!["0".to_string()];
    let mut pts: Vec<(usize, (i32, i32, i32))> = vec![(0, first)];
    let mut lines = Vec::new();
    type Line = (u32, (i32, i32, i32), (i32, i32, i32));
    let send = |center: (i32, i32, i32),
                pts: &[(usize, (i32, i32, i32))],
                names: &[String],
                lines: &[Line],
                count: i32| {
        let points: Vec<PrimitivePoint<'_>> = pts
            .iter()
            .map(|&(n, at)| (names[n].as_str(), RED, true, at))
            .collect();
        send_to_client(
            world,
            client_id,
            sp::ex_server_primitive_shapes(&format!("ZoneBuilder{count}"), center, &points, lines),
        );
    };
    for i in 1..locations.len() {
        if i % 10 == 0 {
            send(center, &pts, &names, &lines, count);
            count += 1;
            let prev = locations[i - 1];
            center = (prev.0, prev.1, 65535 + prev.2);
            pts.clear();
            lines.clear();
        }
        names.push(i.to_string());
        pts.push((i, locations[i]));
        lines.push((GREEN, locations[i - 1], locations[i]));
    }
    send(center, &pts, &names, &lines, count);
}

/// `clearZone`: drops the list and blanks each drawing packet.
fn clear_zone(world: &mut World, client_id: u32, gm: i32) {
    let Some(ZoneBuildPoints(locations)) = world.objects.remove_component::<ZoneBuildPoints>(&gm)
    else {
        return;
    };
    if locations.is_empty() {
        return;
    }
    let blank = [("", GREEN, false, (0, 0, i32::from(i16::MIN)))];
    let (px, py) =
        crate::game_loop::space::position::maybe_position(world, gm).map_or((0, 0), |p| (p.x, p.y));
    let mut count = 1;
    let mut center = (px, py, -16000);
    for i in 1..locations.len() {
        if i % 10 == 0 {
            send_to_client(
                world,
                client_id,
                sp::ex_server_primitive_shapes(&format!("ZoneBuilder{count}"), center, &blank, &[]),
            );
            count += 1;
            center = (locations[i - 1].0, locations[i - 1].1, -16000);
        }
    }
    send_to_client(
        world,
        client_id,
        sp::ex_server_primitive_shapes(&format!("ZoneBuilder{count}"), center, &blank, &[]),
    );
}

/// `deleteEntry`.
fn delete_entry(world: &mut World, client_id: u32, gm: i32, entry: i32) {
    let Some(locations) = world
        .objects
        .get_component::<ZoneBuildPoints>(&gm)
        .map(|z| z.0.clone())
    else {
        return;
    };
    if entry < 0 || entry as usize >= locations.len() {
        return;
    }
    let modified: Vec<_> = locations
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != entry as usize)
        .map(|(_, &l)| l)
        .collect();
    if modified.len() <= 1 {
        clear_zone(world, client_id, gm);
    } else {
        world.objects.add_components(&gm, ZoneBuildPoints(modified));
        display_zones(world, client_id, gm);
    }
}

/// `DlgAnswer`'s `ADMIN_SAVE_ZONE` branch: claimed by the pending action
/// on an `S1_3` answer; a "no" just drops it.
pub(crate) fn handle_save_answer(
    world: &mut World,
    client_id: u32,
    gm: i32,
    message_id: i32,
    answer: i32,
) -> bool {
    if message_id != sp::S1_3_MESSAGE_ID
        || world
            .objects
            .remove_component::<ZoneSavePending>(&gm)
            .is_none()
    {
        return false;
    }
    if answer != 0 {
        build_zone(world, client_id, gm);
    }
    true
}

/// `buildZone`.
fn build_zone(world: &mut World, client_id: u32, gm: i32) {
    let locations = points(world, gm);
    let Some(first) = locations.first() else {
        send_message(world, client_id, "No path entries to save.");
        return;
    };
    let name = crate::game_loop::helpers::player_name_or_empty(world, gm);
    let now = commons::util::now_millis();
    let file_name = format!("data/zones/{name}-{now}.xml");
    let mut sb = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    sb.push_str("<list enabled=\"true\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"../xsd/zones.xsd\">\n");
    sb.push_str(&format!(
        "\t<zone name=\"{name}_Zone_{now}\" type=\"ScriptZone\" shape=\"NPoly\" minZ=\"{}\" maxZ=\"{}\">\n",
        first.2 - 1000,
        first.2 + 1000
    ));
    for (x, y, _) in &locations {
        sb.push_str(&format!("\t\t<node X=\"{x}\" Y=\"{y}\" />\n"));
    }
    sb.push_str("\t</zone>\n");
    sb.push_str("</list>");
    match std::fs::write(format!("{}{file_name}", world.data.root), sb) {
        Ok(()) => {
            send_message(world, client_id, &format!("Zone saved at {file_name}"));
            super::use_admin_command(world, client_id, "admin_zone_build_clear", false);
        }
        Err(e) => {
            tracing::warn!("ZoneBuildManager: Failed to save zone file {file_name}: {e}");
            // `FileNotFoundException.getMessage()`: the path and the reason.
            let reason = e.to_string();
            let reason = reason.split(" (os error").next().unwrap_or_default();
            send_message(
                world,
                client_id,
                &format!("Failed to save zone: {file_name} ({reason})"),
            );
        }
    }
}
