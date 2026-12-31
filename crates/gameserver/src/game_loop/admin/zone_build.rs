//! A saved zone takes effect only once merged into one of the files the zone
//! loader reads.

use super::send_message;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use data::enums::AdminTeleportType;
use data::model::Player;
use data::model::components::player::ZoneBuilder;
use network::server_packets::{self, PrimitivePoint};
use std::fmt::Write as _;

const RED: u32 = 0x00FF_0000;
const GREEN: u32 = 0x0000_FF00;
const PER_PACKET: usize = 10;

const HTML_DELETE_BUTTON: &str = "<button value=\"Delete\" action=\"bypass -h admin_zone_build_delete %d\" width=65 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">";

pub(super) fn admin_zone_build(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    match command {
        "admin_zone_build" => send_html(world, client_id, object_id),
        "admin_zone_build_toggle" => {
            let Some(p) = world.objects.get_component_mut::<Player>(&object_id) else {
                return;
            };
            let text = if p.tele_mode == AdminTeleportType::ZonePoint {
                p.tele_mode = AdminTeleportType::Normal;
                "Draw zone disabled. You can move."
            } else {
                p.tele_mode = AdminTeleportType::ZonePoint;
                "Draw zone active. Click on point to record."
            };
            send_message(world, client_id, text);
            send_html(world, client_id, object_id);
        }
        "admin_zone_build_clear" => {
            clear_zone(world, client_id, object_id);
            send_html(world, client_id, object_id);
        }
        "admin_zone_build_delete" => {
            if let Some(entry) = args
                .first()
                .filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|a| a.parse::<usize>().ok())
            {
                delete_entry(world, client_id, object_id, entry);
                send_html(world, client_id, object_id);
            }
        }
        _ => {
            builder_mut(world, object_id).save_pending = true;
            send_to_client(
                world,
                client_id,
                server_packets::confirm_dlg_text("Do you wish to save the zone?"),
            );
        }
    }
}

fn builder_mut(world: &mut World, object_id: i32) -> &mut ZoneBuilder {
    super::gm_state(world, object_id)
}

fn points_of(world: &World, object_id: i32) -> Vec<(i32, i32, i32)> {
    world.comp_or(object_id, Vec::new(), |b: &ZoneBuilder| b.points.clone())
}

fn send_html(world: &World, client_id: u32, object_id: i32) {
    let drawing = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.tele_mode == AdminTeleportType::ZonePoint);
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "zone_builder.htm",
        &[
            ("paths", paths_for_html(&points_of(world, object_id))),
            (
                "movement",
                if drawing {
                    "Disable Draw"
                } else {
                    "Enable Draw"
                }
                .to_string(),
            ),
        ],
    );
}

fn paths_for_html(points: &[(i32, i32, i32)]) -> String {
    if points.is_empty() {
        return String::new();
    }
    let mut sb = String::from("<table width=300>");
    for (i, (x, y, z)) in points.iter().enumerate() {
        let _ = write!(
            sb,
            "<tr><td width=20>{i}</td><td width=120>X: {x} Y: {y} Z: {z}</td><td width=80>{}</td></tr>",
            HTML_DELETE_BUTTON.replace("%d", &i.to_string())
        );
    }
    sb.push_str("</table>");
    sb
}

pub(crate) fn add_point(world: &mut World, object_id: i32, client_id: u32, at: (i32, i32, i32)) {
    builder_mut(world, object_id).points.push(at);
    let (x, y, z) = at;
    send_message(
        world,
        client_id,
        &format!("Point saved [Location] X: {x} Y: {y} Z: {z} Heading: 0"),
    );
    display_zones(world, client_id, object_id);
    send_html(world, client_id, object_id);
}

fn packet_count(n: usize) -> usize {
    if n == 0 { 0 } else { 1 + (n - 1) / PER_PACKET }
}

fn display_zones(world: &World, client_id: u32, object_id: i32) {
    let points = points_of(world, object_id);
    if points.is_empty() {
        return;
    }
    let names: Vec<String> = (0..points.len()).map(|i| i.to_string()).collect();
    let mut chunk_start = 0;
    while chunk_start < points.len() {
        let chunk_end = (chunk_start + PER_PACKET).min(points.len());
        let anchor = points[chunk_start.saturating_sub(1)];
        let pts: Vec<PrimitivePoint<'_>> = (chunk_start..chunk_end)
            .map(|i| PrimitivePoint {
                name: &names[i],
                rgb: RED,
                name_colored: true,
                at: points[i],
            })
            .collect();
        let lines: Vec<_> = (chunk_start.max(1)..chunk_end)
            .map(|i| (GREEN, points[i - 1], points[i]))
            .collect();
        send_to_client(
            world,
            client_id,
            server_packets::ex_server_primitive_with_points(
                &format!("ZoneBuilder{}", chunk_start / PER_PACKET + 1),
                anchor.0,
                anchor.1,
                65535 + anchor.2,
                &pts,
                &lines,
            ),
        );
        chunk_start = chunk_end;
    }
}

/// A packet is erased by resending its name with a lone point at z `i16::MIN`.
fn erase_frame(world: &World, client_id: u32, number: usize, x: i32, y: i32) {
    send_to_client(
        world,
        client_id,
        server_packets::ex_server_primitive_with_points(
            &format!("ZoneBuilder{number}"),
            x,
            y,
            -16000,
            &[PrimitivePoint {
                name: "",
                rgb: GREEN,
                name_colored: false,
                at: (0, 0, i32::from(i16::MIN)),
            }],
            &[],
        ),
    );
}

fn clear_zone(world: &mut World, client_id: u32, object_id: i32) {
    let points = std::mem::take(&mut builder_mut(world, object_id).points);
    if points.is_empty() {
        return;
    }
    let Some((gx, gy, _)) = crate::game_loop::space::position::pos_of(world, object_id) else {
        return;
    };
    for number in 1..=packet_count(points.len()) {
        let (x, y) = if number == 1 {
            (gx, gy)
        } else {
            let p = points[(number - 1) * PER_PACKET - 1];
            (p.0, p.1)
        };
        erase_frame(world, client_id, number, x, y);
    }
}

fn delete_entry(world: &mut World, client_id: u32, object_id: i32, entry: usize) {
    let points = points_of(world, object_id);
    if entry >= points.len() {
        return;
    }
    if points.len() - 1 <= 1 {
        clear_zone(world, client_id, object_id);
        return;
    }
    let before = packet_count(points.len());
    let b = builder_mut(world, object_id);
    b.points.remove(entry);
    let after = packet_count(b.points.len());
    let anchor = b.points[b.points.len() - 1];
    for number in after + 1..=before {
        erase_frame(world, client_id, number, anchor.0, anchor.1);
    }
    display_zones(world, client_id, object_id);
}

pub(crate) fn handle_save_answer(
    world: &mut World,
    object_id: i32,
    client_id: u32,
    yes: bool,
) -> bool {
    let Some(b) = world.objects.get_component_mut::<ZoneBuilder>(&object_id) else {
        return false;
    };
    if !std::mem::take(&mut b.save_pending) {
        return false;
    }
    if yes {
        build_zone(world, client_id, object_id);
    }
    true
}

fn build_zone(world: &mut World, client_id: u32, object_id: i32) {
    let points = points_of(world, object_id);
    if points.is_empty() {
        send_message(world, client_id, "No path entries to save.");
        return;
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    let now = world.now_millis();
    let file_name = format!("data/zones/{name}-{now}.xml");
    let z = points[0].2;
    let mut sb = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    sb.push_str("<list enabled=\"true\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"../xsd/zones.xsd\">\n");
    let _ = writeln!(
        sb,
        "\t<zone name=\"{name}_Zone_{now}\" type=\"ScriptZone\" shape=\"NPoly\" minZ=\"{}\" maxZ=\"{}\">",
        z - 1000,
        z + 1000
    );
    for (x, y, _) in &points {
        let _ = writeln!(sb, "\t\t<node X=\"{x}\" Y=\"{y}\" />");
    }
    sb.push_str("\t</zone>\n</list>");
    let path = format!("{}{file_name}", world.data.root);
    if let Err(e) = std::fs::write(&path, sb) {
        tracing::warn!("Could not save zone to {path}: {e}");
        return;
    }
    send_message(world, client_id, &format!("Zone saved at {file_name}"));
    super::use_admin_command(world, client_id, "admin_zone_build_clear", false);
}
