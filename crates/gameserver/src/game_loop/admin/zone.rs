//! `AdminZone` — `//zone_check`, `//zone_visual` and `//zone_visual_clear`.
//!
//! Kept from Java:
//!
//! * `//zone_check` sends `zone.htm` first (a missing page is `setHtml`'s
//!   `NullPointerException` and stops the command), then the map region,
//!   geo region and closest town lines and, outside an instance, the four
//!   `getTeleToLocation` targets. A target with nowhere to go is the
//!   `NullPointerException` of `loc.getX()`.
//! * `//zone_visual` with no argument is the tokenizer's
//!   `NoSuchElementException`, a bad id the `NumberFormatException`, an
//!   unknown id the `NullPointerException` of `getZoneById`. Only `all`
//!   reopens the page. The markers are adena at the GM's Z + 5, every 10
//!   units along each zone's border.
//! * `//zone_visual_clear` decays every marker and reopens the page.
//!
//! The zone list and `all` walk every zone at the GM's position, disabled
//! ones too, as `ZoneManager.getZones` does. Java's spawn-territory walk
//! finds nothing on this datapack (no `NpcSpawnTerritory` zone), so it is
//! left out.
//!
//! Port shape: a zone the XML gives no id has id 0 here where Java numbers
//! it from 300001 in load order, so the list prints its name without an id
//! either way but `//zone_visual <id>` can't reach it. The page's flags read
//! the port's zone predicates, so NO_STORE and NO_SUMMON_FRIEND show the
//! `NoStoreZone` and `NoSummonFriendZone`/prison sets those predicates hold.

use crate::data::item_data::ADENA_ID;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::helpers::send_sys_message;
use crate::game_loop::space::map_region::{TeleportWhereType, tele_to_location};
use crate::game_loop::space::position::{self, maybe_position};
use crate::game_loop::space::zones::{has_zone_flag, in_zone};
use crate::world::World;

pub(super) fn admin_zone(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let command = st.next().unwrap_or_default();
    if command.eq_ignore_ascii_case("admin_zone_check") {
        zone_check(world, client_id, object_id, full);
    } else if command.eq_ignore_ascii_case("admin_zone_visual") {
        let Some(next) = st.next() else {
            super::handler_exception(world, client_id, full, "java.util.NoSuchElementException");
            return;
        };
        let Some(pos) = maybe_position(world, object_id) else {
            return;
        };
        if next.eq_ignore_ascii_case("all") {
            let forms: Vec<_> = world
                .data
                .zone_data
                .zones_at(pos.x, pos.y, pos.z)
                .map(|z| z.territory.form.clone())
                .collect();
            for form in &forms {
                visualize(world, form, pos.z);
            }
            show_html(world, client_id, object_id, full);
        } else {
            let Ok(zone_id) = next.parse::<i32>() else {
                super::handler_nfe(world, client_id, full, next);
                return;
            };
            let form = world
                .data
                .zone_data
                .zones
                .iter()
                .find(|z| z.id == zone_id && z.id != 0)
                .map(|z| z.territory.form.clone());
            let Some(form) = form else {
                super::handler_exception(
                    world,
                    client_id,
                    full,
                    "java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.zone.ZoneType.visualizeZone(int)\" because the return value of \"org.l2jmobius.gameserver.managers.ZoneManager.getZoneById(int)\" is null",
                );
                return;
            };
            visualize(world, &form, pos.z);
        }
    } else if command.eq_ignore_ascii_case("admin_zone_visual_clear") {
        let markers = std::mem::take(&mut world.zone_debug_items);
        for oid in markers {
            if let Some(region) = position::region_cell_of(world, oid) {
                crate::game_loop::items::ground_items::despawn_ground_item(world, oid, region);
            }
        }
        show_html(world, client_id, object_id, full);
    }
}

fn zone_check(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if !show_html(world, client_id, object_id, full) {
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let regions = &world.data.map_region;
    let line = format!(
        "MapRegion: x:{} y:{} ({})",
        crate::data::map_region::map_region_x(pos.x),
        crate::data::map_region::map_region_y(pos.y),
        regions.loc_id_at(pos.x, pos.y)
    );
    let town = format!("Closest Town: {}", regions.closest_town_name(pos.x, pos.y));
    send_sys_message(world, client_id, &line);
    let geo_x = (((pos.x - -327680) >> 4) >> 11) + 10;
    let geo_y = (((pos.y - -262144) >> 4) >> 11) + 10;
    send_sys_message(world, client_id, &format!("GeoRegion: {geo_x}_{geo_y}"));
    send_sys_message(world, client_id, &town);
    // "Prevent exit instance variable deletion."
    if crate::game_loop::helpers::instance_of(world, object_id) != 0 {
        return;
    }
    for (label, where_) in [
        ("Castle", TeleportWhereType::Castle),
        ("ClanHall", TeleportWhereType::ClanHall),
        ("SiegeFlag", TeleportWhereType::SiegeFlag),
        ("Town", TeleportWhereType::Town),
    ] {
        let Some((x, y, z)) = tele_to_location(world, object_id, where_) else {
            super::handler_exception(
                world,
                client_id,
                full,
                "java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.Location.getX()\" because \"loc\" is null",
            );
            return;
        };
        send_sys_message(
            world,
            client_id,
            &format!("TeleToLocation ({label}): x:{x} y:{y} z:{z}"),
        );
    }
}

/// `showHtml`: `zone.htm` with a YES/NO per zone flag and the zone list.
fn show_html(world: &World, client_id: u32, object_id: i32, full: &str) -> bool {
    let yes_no = |inside: bool| {
        if inside {
            "<font color=\"LEVEL\">YES</font>".to_string()
        } else {
            "NO".to_string()
        }
    };
    let pos = maybe_position(world, object_id);
    let zones = &world.data.zone_data;
    let at = |f: &dyn Fn(i32, i32, i32) -> bool| pos.is_some_and(|p| f(p.x, p.y, p.z));
    let geo = |kind: ZoneKind| in_zone(world, object_id, kind);
    let flag = |kind: ZoneKind| has_zone_flag(world, object_id, kind);
    let mut list = String::new();
    if let Some(p) = pos {
        for zone in zones.zones_at(p.x, p.y, p.z) {
            if zone.name.is_empty() {
                list.push_str(&zone.id.to_string());
            } else {
                list.push_str(&zone.name);
                if zone.id != 0 && zone.id < 300000 {
                    list.push_str(&format!(" ({})", zone.id));
                }
                list.push_str("<br1>");
            }
            list.push(' ');
        }
    }
    super::menu::send_admin_htm(
        world,
        client_id,
        full,
        1,
        "zone.htm",
        &[
            ("PEACE", yes_no(flag(ZoneKind::Peace))),
            ("PVP", yes_no(flag(ZoneKind::Pvp))),
            ("SIEGE", yes_no(flag(ZoneKind::Siege))),
            ("CASTLE", yes_no(geo(ZoneKind::Castle))),
            ("FORT", yes_no(geo(ZoneKind::Fort))),
            ("HQ", yes_no(geo(ZoneKind::Hq))),
            ("CLANHALL", yes_no(geo(ZoneKind::ClanHall))),
            ("LAND", yes_no(geo(ZoneKind::Landing))),
            ("NOLAND", yes_no(geo(ZoneKind::NoLanding))),
            (
                "NOSUMMON",
                yes_no(at(&|x, y, z| zones.in_no_summon_friend_zone(x, y, z))),
            ),
            ("WATER", yes_no(flag(ZoneKind::Water))),
            ("FISHING", yes_no(geo(ZoneKind::Fishing))),
            ("SWAMP", yes_no(geo(ZoneKind::Swamp))),
            ("DANGER", yes_no(geo(ZoneKind::Effect))),
            (
                "NOSTORE",
                yes_no(at(&|x, y, z| zones.in_no_store_zone(x, y, z))),
            ),
            ("SCRIPT", yes_no(geo(ZoneKind::Script))),
            ("TAX", yes_no(geo(ZoneKind::Tax))),
            ("ZLIST", list),
        ],
    )
}

/// `visualizeZone(z)`: `dropDebugItem(ADENA_ID, 1, x, y, z)` along the
/// border, each spawned at `z + 5` and kept for `clearDebugItems`.
fn visualize(world: &mut World, form: &crate::data::spawn_data::ZoneForm, z: i32) {
    let mut points = Vec::new();
    border_points(form, &mut points);
    for (x, y) in points {
        let oid = crate::game_loop::items::ground_items::spawn_ground_item(
            world,
            ADENA_ID,
            1,
            0,
            x,
            y,
            z + 5,
            0,
            crate::game_loop::items::ground_items::DropSource::Npc,
        );
        world.zone_debug_items.push(oid);
    }
}

/// `ZoneForm.visualizeZone`, one arm per shape. `STEP` is Java's 10.
fn border_points(form: &crate::data::spawn_data::ZoneForm, out: &mut Vec<(i32, i32)>) {
    use crate::data::spawn_data::ZoneForm;
    const STEP: i32 = 10;
    match form {
        ZoneForm::NPoly { xs, ys } => {
            for i in 0..xs.len() {
                let next = (i + 1) % xs.len();
                let (vx, vy) = (xs[next] - xs[i], ys[next] - ys[i]);
                let length = ((vx * vx + vy * vy) as f64).sqrt() / f64::from(STEP);
                if length <= 0.0 {
                    continue;
                }
                let mut o = 1.0;
                while o <= length {
                    out.push((
                        xs[i] + (o / length * f64::from(vx)) as i32,
                        ys[i] + (o / length * f64::from(vy)) as i32,
                    ));
                    o += 1.0;
                }
            }
        }
        ZoneForm::Cuboid { x1, x2, y1, y2 } => {
            let mut x = *x1;
            while x < *x2 {
                out.push((x, *y1));
                out.push((x, *y2));
                x += STEP;
            }
            let mut y = *y1;
            while y < *y2 {
                out.push((*x1, y));
                out.push((*x2, y));
                y += STEP;
            }
        }
        ZoneForm::Cylinder { x, y, rad } => {
            let count = ((2.0 * std::f64::consts::PI * f64::from(*rad)) / f64::from(STEP)) as i32;
            if count <= 0 {
                return;
            }
            let angle = (2.0 * std::f64::consts::PI) / f64::from(count);
            for i in 0..count {
                out.push((
                    x + ((angle * f64::from(i)).cos() * f64::from(*rad)) as i32,
                    y + ((angle * f64::from(i)).sin() * f64::from(*rad)) as i32,
                ));
            }
        }
    }
}
