use crate::game_loop::helpers::{send_message, send_to_client as send};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::{pos_of, region_cell_of};
use crate::game_loop::world::World;
use data::model::components::space::DebugDraw;
use network::server_packets;
const GREEN: u32 = 0x0000_FF00;
const RED: u32 = 0x00FF_0000;
const BLUE: u32 = 0x0000_00FF;
const BLACK: u32 = 0x0000_0000;

const DOOR_TICKS: u64 = 30;
const GEO_TICKS: u64 = 15;
const MOVE_TICKS: u64 = 1;

/// Erasing is re-sending the drawing's name with a single zero-length black
/// line.
fn erase(name: &str, x: i32, y: i32) -> Vec<u8> {
    server_packets::ex_server_primitive(
        name,
        x,
        y,
        -16000,
        &[(BLACK, (x, y, -16000), (x, y, -16000))],
    )
}

fn state_mut(world: &mut World, object_id: i32) -> &mut DebugDraw {
    super::gm_state(world, object_id)
}

pub(crate) fn flags(world: &World, object_id: i32) -> (bool, bool, bool) {
    world.comp_or(object_id, (false, false, false), |d: &DebugDraw| {
        (d.doors, d.geo, d.movement)
    })
}

fn moved_over(a: (i32, i32, i32), b: (i32, i32, i32), dist: i64) -> bool {
    let dx = i64::from(a.0 - b.0);
    let dy = i64::from(a.1 - b.1);
    dx * dx + dy * dy > dist * dist
}

fn draw_doors(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, pz)) = pos_of(world, object_id) else {
        return;
    };
    let Some(region) = region_cell_of(world, object_id) else {
        return;
    };
    let mut new_doors: Vec<(i32, Vec<u8>)> = Vec::new();
    {
        let shown = &state_mut(world, object_id).shown_doors.clone();
        for oid in world.doors_visible_from(region) {
            let Some(door) = world.objects.get_component::<data::model::door::Door>(&oid) else {
                continue;
            };
            if shown.contains(&door.door_id) {
                continue;
            }
            let Some(t) = world.data.door_data.get(door.door_id) else {
                continue;
            };
            let open = world.geo.doors.is_open(door.door_id);
            let color = if open { GREEN } else { RED };
            let (zmin, zmax) = (t.node_z, t.node_z + t.height);
            let c = |i: usize| (t.node_x[i], t.node_y[i]);
            let lines = vec![
                (color, (c(0).0, c(0).1, zmin), (c(1).0, c(1).1, zmin)),
                (color, (c(1).0, c(1).1, zmin), (c(2).0, c(2).1, zmax)),
                (color, (c(2).0, c(2).1, zmax), (c(3).0, c(3).1, zmax)),
                (color, (c(3).0, c(3).1, zmax), (c(0).0, c(0).1, zmin)),
                (color, (c(0).0, c(0).1, zmax), (c(1).0, c(1).1, zmax)),
                (color, (c(1).0, c(1).1, zmax), (c(2).0, c(2).1, zmin)),
                (color, (c(2).0, c(2).1, zmin), (c(3).0, c(3).1, zmin)),
                (color, (c(3).0, c(3).1, zmin), (c(0).0, c(0).1, zmax)),
                (color, (c(0).0, c(0).1, zmin), (c(1).0, c(1).1, zmax)),
                (color, (c(2).0, c(2).1, zmin), (c(3).0, c(3).1, zmax)),
                (color, (c(0).0, c(0).1, zmax), (c(1).0, c(1).1, zmin)),
                (color, (c(2).0, c(2).1, zmax), (c(3).0, c(3).1, zmin)),
            ];
            new_doors.push((
                door.door_id,
                server_packets::ex_server_primitive(
                    &format!("Door{}", door.door_id),
                    px,
                    py,
                    -16000,
                    &lines,
                ),
            ));
        }
    }
    for (door_id, pkt) in new_doors {
        send(world, client_id, pkt);
        send_message(world, client_id, &format!("Found door {door_id}"));
        state_mut(world, object_id).shown_doors.push(door_id);
    }
    state_mut(world, object_id).door_anchor = (px, py, pz);
}

pub(super) fn admin_showdoors(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full.contains("off") {
        clear_doors(world, client_id, object_id);
    } else {
        draw_doors(world, client_id, object_id);
    }
}

fn clear_doors(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, _)) = pos_of(world, object_id) else {
        return;
    };
    let shown = std::mem::take(&mut state_mut(world, object_id).shown_doors);
    for door_id in shown {
        send(world, client_id, erase(&format!("Door{door_id}"), px, py));
    }
}

const GEO_RADIUS: i32 = 20;
const CELLS_PER_PACKET: i32 = 40;

fn draw_geo_grid(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, pz)) = pos_of(world, object_id) else {
        return;
    };
    let geo = world.geo.clone();
    let pgx = geo.get_geo_x(px);
    let pgy = geo.get_geo_y(py);
    let mut lines: Vec<(u32, (i32, i32, i32), (i32, i32, i32))> = Vec::new();
    let mut cell_count = 0;
    let mut packet_idx = 0;
    for dx in -GEO_RADIUS..=GEO_RADIUS {
        for dy in -GEO_RADIUS..=GEO_RADIUS {
            if cell_count >= CELLS_PER_PACKET {
                cell_count = 0;
                send(
                    world,
                    client_id,
                    server_packets::ex_server_primitive(
                        &format!("DebugGrid_{packet_idx}"),
                        px,
                        py,
                        -16000,
                        &lines,
                    ),
                );
                packet_idx += 1;
                lines.clear();
            }
            let gx = pgx + dx;
            let gy = pgy + dy;
            let x = geo.get_world_x(gx);
            let y = geo.get_world_y(gy);
            let z = geo.get_height(x, y, pz);
            // The exits of the layer at the drawn height, not at the GM's own
            // z.
            let nswe = geo.nearest_nswe(gx, gy, z);
            let dir = |mask: u8| if nswe & mask != 0 { GREEN } else { RED };
            let col = dir(geo::NSWE_NORTH);
            lines.push((col, (x - 1, y - 7, z), (x + 1, y - 7, z)));
            lines.push((col, (x - 2, y - 6, z), (x + 2, y - 6, z)));
            lines.push((col, (x - 3, y - 5, z), (x + 3, y - 5, z)));
            lines.push((col, (x - 4, y - 4, z), (x + 4, y - 4, z)));
            let col = dir(geo::NSWE_EAST);
            lines.push((col, (x + 7, y - 1, z), (x + 7, y + 1, z)));
            lines.push((col, (x + 6, y - 2, z), (x + 6, y + 2, z)));
            lines.push((col, (x + 5, y - 3, z), (x + 5, y + 3, z)));
            lines.push((col, (x + 4, y - 4, z), (x + 4, y + 4, z)));
            let col = dir(geo::NSWE_SOUTH);
            lines.push((col, (x - 1, y + 7, z), (x + 1, y + 7, z)));
            lines.push((col, (x - 2, y + 6, z), (x + 2, y + 6, z)));
            lines.push((col, (x - 3, y + 5, z), (x + 3, y + 5, z)));
            lines.push((col, (x - 4, y + 4, z), (x + 4, y + 4, z)));
            let col = dir(geo::NSWE_WEST);
            lines.push((col, (x - 7, y - 1, z), (x - 7, y + 1, z)));
            lines.push((col, (x - 6, y - 2, z), (x - 6, y + 2, z)));
            lines.push((col, (x - 5, y - 3, z), (x - 5, y + 3, z)));
            lines.push((col, (x - 4, y - 4, z), (x - 4, y + 4, z)));
            cell_count += 1;
        }
    }
    send(
        world,
        client_id,
        server_packets::ex_server_primitive(
            &format!("DebugGrid_{packet_idx}"),
            px,
            py,
            -16000,
            &lines,
        ),
    );
    state_mut(world, object_id).geo_anchor = (px, py, pz);
}

fn clear_geo_grid(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, _)) = pos_of(world, object_id) else {
        return;
    };
    let total = (2 * GEO_RADIUS + 1) * (2 * GEO_RADIUS + 1);
    let packets = total / CELLS_PER_PACKET + 1;
    for i in 0..packets {
        send(world, client_id, erase(&format!("DebugGrid_{i}"), px, py));
    }
}

pub(super) fn admin_geogrid(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.first().is_some_and(|a| a.eq_ignore_ascii_case("off")) {
        clear_geo_grid(world, client_id, object_id);
    } else {
        draw_geo_grid(world, client_id, object_id);
    }
}

fn draw_move_line(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, pz)) = pos_of(world, object_id) else {
        return;
    };
    let mv = world
        .objects
        .get_component::<data::model::components::space::Movement>(&object_id)
        .map(|m| {
            (
                (m.0.dest_x, m.0.dest_y, m.0.dest_z),
                m.0.geo_path.as_ref().map(|g| g.points.clone()),
            )
        });
    let Some((dest, path)) = mv else {
        state_mut(world, object_id).move_anchor = (px, py, pz);
        return;
    };
    let mut lines = vec![(GREEN, (px, py, pz), dest)];
    if let Some(points) = &path {
        for pair in points.windows(2) {
            lines.push((BLUE, pair[0], pair[1]));
        }
        let st = state_mut(world, object_id);
        if st.last_path.as_ref() == Some(points) {
            return;
        }
        st.last_path = Some(points.clone());
        st.move_anchor = (px, py, pz);
    } else {
        let st = state_mut(world, object_id);
        if st.last_dest.is_some_and(|prev| !moved_over(prev, dest, 15)) {
            return;
        }
        st.last_dest = Some(dest);
        st.last_path = None;
        st.move_anchor = (px, py, pz);
    }
    send(
        world,
        client_id,
        server_packets::ex_server_primitive("DebugMove", px, py, -16000, &lines),
    );
}

fn clear_move_line(world: &mut World, client_id: u32, object_id: i32) {
    let Some((px, py, _)) = pos_of(world, object_id) else {
        return;
    };
    send(world, client_id, erase("DebugMove", px, py));
    let st = state_mut(world, object_id);
    st.last_dest = None;
    st.last_path = None;
}

pub(super) fn set_debug(world: &mut World, client_id: u32, object_id: i32, kind: &str, on: bool) {
    match kind {
        "doors" => {
            let was = state_mut(world, object_id).doors;
            state_mut(world, object_id).doors = on;
            if on && !was {
                draw_doors(world, client_id, object_id);
                world.scheduler.schedule(
                    world.tick + DOOR_TICKS,
                    ScheduledTask::DebugDoorTick { object_id },
                );
            } else if !on && was {
                clear_doors(world, client_id, object_id);
            }
            send_message(
                world,
                client_id,
                &format!(
                    "Door debugging is {}",
                    if on { "enabled." } else { "disabled." }
                ),
            );
        }
        "geodata" => {
            let was = state_mut(world, object_id).geo;
            state_mut(world, object_id).geo = on;
            if on && !was {
                draw_geo_grid(world, client_id, object_id);
                world.scheduler.schedule(
                    world.tick + GEO_TICKS,
                    ScheduledTask::DebugGeoTick { object_id },
                );
            } else if !on && was {
                clear_geo_grid(world, client_id, object_id);
            }
            send_message(
                world,
                client_id,
                &format!(
                    "Geodata debugging is {}",
                    if on { "enabled." } else { "disabled." }
                ),
            );
        }
        "movement" => {
            let was = state_mut(world, object_id).movement;
            if on
                && !was
                && world
                    .objects
                    .has_component::<data::model::components::space::Movement>(&object_id)
            {
                send_message(world, client_id, "Cannot start debugging while moving.");
                return;
            }
            state_mut(world, object_id).movement = on;
            if on && !was {
                draw_move_line(world, client_id, object_id);
                world.scheduler.schedule(
                    world.tick + MOVE_TICKS,
                    ScheduledTask::DebugMoveTick { object_id },
                );
            } else if !on && was {
                clear_move_line(world, client_id, object_id);
            }
            send_message(
                world,
                client_id,
                &format!(
                    "Movement debugging is {}",
                    if on { "enabled." } else { "disabled." }
                ),
            );
        }
        _ => {}
    }
}

fn tick_client(world: &World, object_id: i32) -> Option<u32> {
    super::helpers::client_for_player(world, object_id)
}

pub(crate) fn door_tick(world: &mut World, object_id: i32) {
    let (doors, ..) = flags(world, object_id);
    let Some(client_id) = tick_client(world, object_id) else {
        return;
    };
    if !doors {
        return;
    }
    let anchor = state_mut(world, object_id).door_anchor;
    if pos_of(world, object_id).is_some_and(|p| moved_over(p, anchor, 15)) {
        draw_doors(world, client_id, object_id);
    }
    world.scheduler.schedule(
        world.tick + DOOR_TICKS,
        ScheduledTask::DebugDoorTick { object_id },
    );
}

pub(crate) fn geo_tick(world: &mut World, object_id: i32) {
    let (_, geo, movement) = flags(world, object_id);
    let Some(client_id) = tick_client(world, object_id) else {
        return;
    };
    if !geo {
        return;
    }
    let anchor = state_mut(world, object_id).geo_anchor;
    if !movement && pos_of(world, object_id).is_some_and(|p| moved_over(p, anchor, 15)) {
        draw_geo_grid(world, client_id, object_id);
    }
    world.scheduler.schedule(
        world.tick + GEO_TICKS,
        ScheduledTask::DebugGeoTick { object_id },
    );
}

pub(crate) fn move_tick(world: &mut World, object_id: i32) {
    let (.., movement) = flags(world, object_id);
    let Some(client_id) = tick_client(world, object_id) else {
        return;
    };
    if !movement {
        return;
    }
    let anchor = state_mut(world, object_id).move_anchor;
    if pos_of(world, object_id).is_some_and(|p| moved_over(p, anchor, 15)) {
        draw_move_line(world, client_id, object_id);
    } else if state_mut(world, object_id).last_dest.is_some()
        || state_mut(world, object_id).last_path.is_some()
    {
        clear_move_line(world, client_id, object_id);
    }
    world.scheduler.schedule(
        world.tick + MOVE_TICKS,
        ScheduledTask::DebugMoveTick { object_id },
    );
}

use data::model::region::{
    REGION_OFFSET_X, REGION_OFFSET_Y, REGIONS_X, REGIONS_Y, REGIONS_Z, WORLD_Z_MIN, Z_REGION_SIZE,
};
const ORANGE: u32 = 0x00FF_C800;

fn java_region(x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
    let (x, y, rz) = data::model::region::region_of(x, y, z);
    let rx = x + REGION_OFFSET_X;
    let ry = y + REGION_OFFSET_Y;
    ((0..=REGIONS_X).contains(&rx) && (0..=REGIONS_Y).contains(&ry)).then_some((rx, ry, rz))
}

/// In-grid neighbours in x, y, z order, with the region itself swapped to the
/// front.
fn surrounding_regions(region: (i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    let (rx, ry, rz) = region;
    let mut out = Vec::with_capacity(27);
    for sx in rx - 1..=rx + 1 {
        for sy in ry - 1..=ry + 1 {
            for sz in rz - 1..=rz + 1 {
                if (0..REGIONS_X).contains(&sx)
                    && (0..REGIONS_Y).contains(&sy)
                    && (0..REGIONS_Z).contains(&sz)
                {
                    out.push((sx, sy, sz));
                }
            }
        }
    }
    if let Some(i) = out.iter().position(|&r| r == region) {
        out.swap(0, i);
    }
    out
}

pub(super) fn admin_regions(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let Some((x, y, z)) = pos_of(world, object_id) else {
        return;
    };
    if command.contains("clear") {
        send(world, client_id, erase("DebugRegion", x, y));
        return;
    }
    let Some(region) = java_region(x, y, z) else {
        return;
    };
    let mut lines = Vec::with_capacity(27 * 12);
    for wr in surrounding_regions(region) {
        let (rx, ry, rz) = wr;
        let min_x = (rx - REGION_OFFSET_X) << data::model::region::REGION_SHIFT;
        let max_x = min_x + (1 << data::model::region::REGION_SHIFT);
        let min_y = (ry - REGION_OFFSET_Y) << data::model::region::REGION_SHIFT;
        let max_y = min_y + (1 << data::model::region::REGION_SHIFT);
        let min_z = WORLD_Z_MIN + rz * Z_REGION_SIZE;
        let max_z = min_z + Z_REGION_SIZE;
        let c = if wr == region { ORANGE } else { GREEN };
        for z in [min_z, max_z] {
            lines.push((c, (min_x, min_y, z), (max_x, min_y, z)));
            lines.push((c, (max_x, min_y, z), (max_x, max_y, z)));
            lines.push((c, (max_x, max_y, z), (min_x, max_y, z)));
            lines.push((c, (min_x, max_y, z), (min_x, min_y, z)));
        }
        for (cx, cy) in [
            (min_x, min_y),
            (max_x, min_y),
            (max_x, max_y),
            (min_x, max_y),
        ] {
            lines.push((c, (cx, cy, min_z), (cx, cy, max_z)));
        }
    }
    send(
        world,
        client_id,
        server_packets::ex_server_primitive("DebugRegion", x, y, -16000, &lines),
    );
}
