//! World-feature commands — `AdminDoorControl` (open/close doors),
//! `AdminZone`/`AdminZones` (zone inspection), `AdminShop` (`//buy`/`//gmshop`),
//! `AdminClan`'s `//clan_info`, `AdminGeodata`'s read-only queries and
//! `AdminPathNode`'s `//path_find`. The geodata *editor* half lives in
//! [`super::geo_editor`].
//!
//! `AdminFence` is [`super::fences`]. Quest-script reload / clan leadership ops / pledge editing likewise need
//! systems (script engine, clan mutation) that are only partially present, so
//! those siblings stay on the not-implemented path.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::npc::doors;
use crate::game_loop::space::position::maybe_position;

use crate::model::door::Door;
use crate::network::server_packets;
use crate::network::trade;
use crate::world::World;

/// `Inventory.ADENA_ID` — Java's zone visualiser drops adena as its marker.
use crate::data::item_data::ADENA_ID;
use crate::game_loop::clans;
use crate::game_loop::combat::target;
use crate::game_loop::space::position;

/// `AdminDoorControl`'s `//open`/`//close [doorId]` and `//openall`/`//closeall`
/// — toggle one door (by template id, or the targeted door) or every door.
/// Java answers only a missing target ("Incorrect target."); a door id that
/// does not parse, an unknown id and the all-doors forms are silent.
pub(super) fn admin_door(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    open: bool,
    all: bool,
    args: &[&str],
) {
    if all {
        // `command.equals(...)`: anything after the word misses the arm.
        if !args.is_empty() {
            return;
        }
        let door_oids: Vec<i32> = world.door_regions.values().flatten().copied().collect();
        for oid in door_oids {
            toggle(world, oid, open);
        }
        return;
    }
    if let Some(token) = args.first() {
        if let Ok(door_id) = token.parse::<i32>() {
            doors::open_close_by_door_id(world, door_id, open);
        }
        return;
    }
    // No id → the targeted door.
    let Some(target) =
        target::current(world, object_id).filter(|oid| world.objects.has_component::<Door>(oid))
    else {
        send_message(world, client_id, "Incorrect target.");
        return;
    };
    toggle(world, target, open);
}

fn toggle(world: &mut World, door_oid: i32, open: bool) {
    if open {
        doors::open_door(world, door_oid);
    } else {
        doors::close_door(world, door_oid);
    }
}

/// Java's `%FLAG%` value: a highlighted YES, or NO.
fn yes_no(on: bool) -> String {
    if on {
        "<font color=\"LEVEL\">YES</font>".to_string()
    } else {
        "NO".to_string()
    }
}

/// `AdminZone.showHtml` — `zone.htm`: one YES/NO per zone kind the GM stands
/// in, and the zones themselves (name and id below 300000, else the bare id).
///
/// Java also lists the spawn territories covering the GM; the port keeps
/// those in `SpawnData`, not the zone index, so they are left out.
fn show_zone_html(world: &World, client_id: u32, object_id: i32) {
    use crate::game_loop::space::zones::in_zone;
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let flag = |kind: ZoneKind| yes_no(in_zone(world, object_id, kind));
    let mut zlist = String::new();
    for zone in world.data.zone_data.zones_at(pos.x, pos.y, pos.z) {
        if zone.name.is_empty() {
            zlist.push_str(&zone.id.to_string());
        } else {
            zlist.push_str(&zone.name);
            if zone.id < 300_000 {
                zlist.push_str(&format!(" ({})", zone.id));
            }
            zlist.push_str("<br1>");
        }
        zlist.push(' ');
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "zone.htm",
        &[
            ("PEACE", flag(ZoneKind::Peace)),
            ("PVP", flag(ZoneKind::Pvp)),
            ("SIEGE", flag(ZoneKind::Siege)),
            ("CASTLE", flag(ZoneKind::Castle)),
            ("FORT", flag(ZoneKind::Fort)),
            ("HQ", flag(ZoneKind::Hq)),
            ("CLANHALL", flag(ZoneKind::ClanHall)),
            ("LAND", flag(ZoneKind::Landing)),
            ("NOLAND", flag(ZoneKind::NoLanding)),
            ("NOSUMMON", flag(ZoneKind::NoSummonFriend)),
            ("WATER", flag(ZoneKind::Water)),
            ("FISHING", flag(ZoneKind::Fishing)),
            ("SWAMP", flag(ZoneKind::Swamp)),
            // `ZoneId.DANGER_AREA` is what the damage and effect zones set.
            (
                "DANGER",
                yes_no(
                    in_zone(world, object_id, ZoneKind::Damage)
                        || in_zone(world, object_id, ZoneKind::Effect),
                ),
            ),
            ("NOSTORE", flag(ZoneKind::NoStore)),
            ("SCRIPT", flag(ZoneKind::Script)),
            ("TAX", flag(ZoneKind::Tax)),
            ("ZLIST", zlist),
        ],
    );
}

/// `AdminZone`'s `//zone_check` — `zone.htm`, then the map region, the geo
/// region, the closest town and (outside an instance) the restart points.
///
/// The castle, clan hall and siege-flag restarts are Java's
/// `getTeleToLocation` for those types; for a GM who owns no such residence
/// (and is in no siege) each falls back to the town point, which is what the
/// port prints for all four.
pub(super) fn admin_zone_check(world: &mut World, client_id: u32, object_id: i32) {
    show_zone_html(world, client_id, object_id);
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let (rx, ry) = crate::data::MapRegionData::tile_of(pos.x, pos.y);
    let loc_id = world
        .data
        .map_region
        .region_at(pos.x, pos.y)
        .map_or(0, |r| r.loc_id);
    send_message(
        world,
        client_id,
        &format!("MapRegion: x:{rx} y:{ry} ({loc_id})"),
    );
    let geo_x = (((pos.x + 327_680) >> 4) >> 11) + 10;
    let geo_y = (((pos.y + 262_144) >> 4) >> 11) + 10;
    send_message(world, client_id, &format!("GeoRegion: {geo_x}_{geo_y}"));
    let town = world
        .data
        .map_region
        .closest_town_name(pos.x, pos.y)
        .to_string();
    send_message(world, client_id, &format!("Closest Town: {town}"));
    if crate::game_loop::helpers::instance_of(world, object_id) != 0 {
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(64) as usize
    } else {
        0
    };
    let (x, y, z) = crate::game_loop::combat::death::restart::town_location(world, object_id, pick)
        .unwrap_or((pos.x, pos.y, pos.z));
    for kind in ["Castle", "ClanHall", "SiegeFlag", "Town"] {
        send_message(
            world,
            client_id,
            &format!("TeleToLocation ({kind}): x:{x} y:{y} z:{z}"),
        );
    }
}

/// `AdminZone`'s `//zone_visual <id|all>` — drop a line of adena along each
/// zone boundary so a GM can *see* where a zone actually is.
///
/// Java's `ZoneForm.visualizeZone(z)`, one implementation per shape, all
/// stepping 10 units and dropping `ADENA_ID` ×1 at the GM's own Z. `all`
/// visualises every zone covering the GM; a numeric argument visualises that
/// zone by id.
///
/// SKIP(census): Java also walks `getSpawnTerritories(activeChar)` on `all` —
/// the spawn-territory polygons out of `spawns.xml`. The port keeps those in
/// `SpawnData` rather than in the zone list, and they are not what the command
/// is for; the zones themselves are.
pub(super) fn admin_zone_visual(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let Some(arg) = args.first() else {
        // Java's `st.nextToken()` throws here; the handler's caller catches
        // nothing, so the command simply does not run.
        return;
    };

    let all = arg.eq_ignore_ascii_case("all");
    let mut points: Vec<(i32, i32)> = Vec::new();
    if all {
        let forms: Vec<_> = world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .map(|z| z.territory.form.clone())
            .collect();
        for form in &forms {
            border_points(form, &mut points);
        }
    } else if let Ok(zone_id) = arg.parse::<i32>() {
        let form = world
            .data
            .zone_data
            .zones
            .iter()
            .find(|z| z.id == zone_id)
            .map(|z| z.territory.form.clone());
        // `getZoneById(id).visualizeZone(...)` throws on an unknown id.
        let Some(form) = form else {
            return;
        };
        border_points(&form, &mut points);
    } else {
        return;
    }

    for (x, y) in points {
        let oid = crate::game_loop::items::ground_items::spawn_ground_item(
            world,
            ADENA_ID,
            1,
            0,
            x,
            y,
            pos.z,
            0,
            crate::game_loop::items::ground_items::DropSource::Npc,
        );
        world.zone_debug_items.push(oid);
    }
    // Java re-serves `zone.htm` after `all`; a single zone answers nothing.
    if all {
        show_zone_html(world, client_id, object_id);
    }
}

/// `//zone_visual_clear` → `ZoneManager.clearDebugItems()`: every marker this
/// GM session dropped decays, and `zone.htm` is served again.
pub(super) fn admin_zone_visual_clear(world: &mut World, client_id: u32, object_id: i32) {
    let markers = std::mem::take(&mut world.zone_debug_items);
    for oid in markers {
        if let Some(region) = position::region_cell_of(world, oid) {
            crate::game_loop::items::ground_items::despawn_ground_item(world, oid, region);
        }
    }
    show_zone_html(world, client_id, object_id);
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

/// `AdminShop`'s `//buy <buyListId>` — open a buy window for a merchant buy-list
/// (admin path skips the npc-allowed check Java also bypasses). No id is
/// "Please specify buylist."; an id that does not parse or names no list is
/// a bare `ActionFailed` (Java logs it).
pub(super) fn admin_buy(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        send_message(world, client_id, "Please specify buylist.");
        return;
    }
    // `Integer.parseInt(command.substring(10))`: the rest of the line.
    let list_id = args.join(" ").parse::<i32>().unwrap_or(-1);
    let Some(list) = world.data.buy_lists.get(list_id) else {
        tracing::warn!("no buylist with id:{list_id}");
        send_to_client(world, client_id, server_packets::action_failed());
        return;
    };
    let refund_items = crate::game_loop::commerce::shop::refund_items_of(world, object_id);
    let Some(inventory) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&object_id)
    else {
        return;
    };
    // Java `AdminShop`: `new BuyList(buyList, activeChar, 0)` — no castle tax.
    send_to_client(
        world,
        client_id,
        trade::buy_list(
            list,
            inventory,
            &world.data,
            0.0,
            world.cfg.rates.rate_siege_guards_price,
            |p| crate::game_loop::commerce::shop::stock_left(world, list_id, p),
        ),
    );
    send_to_client(
        world,
        client_id,
        trade::ex_buy_sell_list_sell(
            inventory,
            &refund_items,
            &world.data,
            false,
            crate::game_loop::servitor::active_pet_collar(world, object_id),
        ),
    );
}

/// `AdminShop`'s `//multisell <listId>` / `//exc_multisell <listId>` — open a
/// multisell list with no NPC (`separateAndSend(listId, player, null, …)`),
/// the `exc` form inventory-only. No or a bad id is "Please specify multisell
/// list ID.".
pub(super) fn admin_multisell(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    inventory_only: bool,
) {
    let Ok(list_id) = args.join(" ").trim().parse::<i32>() else {
        send_message(world, client_id, "Please specify multisell list ID.");
        return;
    };
    crate::game_loop::commerce::multisell::separate_and_send(
        world,
        client_id,
        object_id,
        None,
        list_id,
        inventory_only,
    );
}

/// `AdminClan`'s `//clan_info` — dump the targeted player's clan (name, leader,
/// level, member count).
pub(super) fn admin_clan_info(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    let name = player_name_or_empty(world, target);
    let Some(clan_id) = clans::clan_of(world, target) else {
        // Java sends THE_TARGET_MUST_BE_A_CLAN_MEMBER; that sysstring id isn't
        // in the ported table yet, so fall back to INVALID_TARGET.
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    // The clan hall this clan owns, if any (Java `ClanHall.getOwner()` reverse).
    let clan_hall = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.name.clone())
        .unwrap_or_else(|| "No".into());
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let fort = world
        .forts
        .get(&crate::game_loop::fort::fort_of(world, clan_id))
        .map_or_else(|| "No".into(), |f| f.name.clone());
    // `claninfo.htm` (Java `AdminClan.admin_clan_info`). Castle, reputation and
    // ally are not filled in: the Java "None"/0 defaults.
    let r: Vec<(&str, String)> = vec![
        ("clan_name", clan.name.clone()),
        ("clan_leader", clan.leader_name().to_string()),
        ("clan_level", clan.level.to_string()),
        ("clan_has_castle", "No".into()),
        ("clan_has_clanhall", clan_hall),
        ("clan_has_fortress", fort),
        ("clan_points", "0".into()),
        ("clan_players_count", clan.members.len().to_string()),
        ("clan_ally", "Not in ally".into()),
        ("current_player_objectId", target.to_string()),
        ("current_player_name", name),
    ];
    super::menu::show_admin_html_replace(world, client_id, "claninfo.htm", &r);
}

/// `AdminGeodata`'s read-only queries: `//geo_pos` / `//geo_spawn_pos` (report
/// the GM's geo coordinates + height) and `//geo_can_move` / `//geo_can_see`
/// (line-of-sight from the GM to the current target).
///
/// Both read `getHeight` — `//geo_spawn_pos` is a copy of `//geo_pos` in Java.
pub(super) fn admin_geo_pos(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let geo = &world.geo;
    let (gx, gy) = (geo.get_geo_x(pos.x), geo.get_geo_y(pos.y));
    if !geo.has_geo_pos(gx, gy) {
        send_message(world, client_id, "There is no geodata at this position.");
        return;
    }
    let gz = geo.get_height(pos.x, pos.y, pos.z);
    send_message(
        world,
        client_id,
        &format!(
            "WorldX: {}, WorldY: {}, WorldZ: {}, GeoX: {gx}, GeoY: {gy}, GeoZ: {gz}",
            pos.x, pos.y, pos.z
        ),
    );
}

/// `//geo_can_move` asks the same line-of-sight question as `//geo_can_see`
/// and answers "Can move beeline." / "Can not move beeline!"; `//geo_can_see`
/// answers "Can see target." or `CANNOT_SEE_TARGET`. No target is
/// `INVALID_TARGET`.
pub(super) fn admin_geo_can_see(world: &mut World, client_id: u32, object_id: i32, can_move: bool) {
    let Some(target) = target::current(world, object_id) else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    let (Some(a), Some(b)) = (
        maybe_position(world, object_id),
        maybe_position(world, target),
    ) else {
        return;
    };
    let visible = world
        .geo_of(object_id)
        .can_see_target(a.x, a.y, a.z, b.x, b.y, b.z);
    match (can_move, visible) {
        (true, true) => send_message(world, client_id, "Can move beeline."),
        (true, false) => send_message(world, client_id, "Can not move beeline!"),
        (false, true) => send_message(world, client_id, "Can see target."),
        (false, false) => {
            send_sm_bare_to_client(world, client_id, server_packets::sm_ids::CANNOT_SEE_TARGET)
        }
    }
}

/// `AdminGeodata`'s `//geomap` — the geodata tile (region file) the GM stands in
/// plus that tile's world bounds.
pub(super) fn admin_geomap(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let ((tx, ty), (min_x, min_y), (max_x, max_y)) = world.geo.geomap_tile(pos.x, pos.y);
    send_message(
        world,
        client_id,
        &format!("GeoMap: {tx}_{ty} ({min_x},{min_y} to {max_x},{max_y})"),
    );
}

/// `AdminGeodata`'s `//geocell` — the geo cell (geoX/geoY), its nearest Z and
/// the cell-center world coords at the GM's position.
pub(super) fn admin_geocell(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let geo = &world.geo;
    let (gx, gy) = (geo.get_geo_x(pos.x), geo.get_geo_y(pos.y));
    let gz = geo.get_nearest_z(gx, gy, pos.z);
    let (wx, wy) = (geo.get_world_x(gx), geo.get_world_y(gy));
    send_message(
        world,
        client_id,
        &format!("GeoCell: {gx}, {gy}. XYZ ({wx}, {wy}, {gz})"),
    );
}

/// `AdminPathNode`'s `//path_find` — run the cell pathfinder from the GM to
/// their target and dump every node of the route, Java's `PathFinding.findPath`
/// with `playable = true`.
pub(super) fn admin_path_find(world: &mut World, client_id: u32, object_id: i32) {
    if world.path_finding < 1 {
        send_message(world, client_id, "PathFinding is disabled.");
        return;
    }
    let Some(target) = target::current(world, object_id) else {
        send_message(world, client_id, "No Target!");
        return;
    };
    let (Some(from), Some(to)) = (
        maybe_position(world, object_id),
        maybe_position(world, target),
    ) else {
        return;
    };
    let path = crate::geo::path::find_path(
        world.geo_of(object_id),
        &world.path_cfg,
        (from.x, from.y, from.z),
        (to.x, to.y, to.z),
        true,
    );
    let Some(path) = path else {
        send_message(world, client_id, "No Route!");
        return;
    };
    for (x, y, z) in path {
        send_message(world, client_id, &format!("x:{x} y:{y} z:{z}"));
    }
}

// ---------------------------------------------------------------------------
// `AdminShutdown` + `AdminLogin` (category-4 sweep)
// ---------------------------------------------------------------------------

/// Java's `Shutdown` countdown announce marks (seconds).
const SHUTDOWN_MARKS: &[u64] = &[
    540, 480, 420, 360, 300, 240, 180, 120, 60, 30, 10, 5, 4, 3, 2, 1,
];

/// `Shutdown.sendServerQuit`: "The server will be coming down in $s1 sec.
/// Please find a safe place to log out." to everyone online.
fn send_server_quit(world: &World, seconds: u64) {
    let packet = server_packets::system_message_with(
        server_packets::sm_ids::THE_SERVER_WILL_BE_COMING_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT,
        &[server_packets::SmParam::Int(seconds as i32)],
    );
    world.broadcast_to_all_online(&packet);
}

/// `LoginServerThread.setServerStatus`: push the listing status to the login
/// server and remember it (`getServerStatus` reads it back).
fn set_server_status(world: &mut World, value: i32) {
    use crate::loginlink::{LoginLinkCommand, status};
    world.login.server_status = value;
    let _ = world.login.link.send(LoginLinkCommand::ServerStatus {
        attrs: vec![(status::SERVER_LIST_STATUS, value)],
    });
}

/// `Shutdown.countdown`'s "Prevent players from logging in": with a minute or
/// less to go the server is listed as down.
fn close_logins_near_the_end(world: &mut World, remaining_secs: u64) {
    use crate::loginlink::status;
    if remaining_secs <= 60 && world.login.server_status != status::STATUS_DOWN {
        set_server_status(world, status::STATUS_DOWN);
    }
}

/// Java `StringUtil.isNumeric`: non-empty, every char a digit.
pub(super) fn is_numeric(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// `AdminShutdown`'s `//server_shutdown <sec>` / `//server_restart <sec>`
/// (`substring(22)` / `substring(21)`): a number starts the countdown (Java
/// `Shutdown.startShutdown(activeChar, …)`); anything else is the usage line
/// and the form; nothing at all is the form alone (`shutdown.htm`).
///
/// The final tick requests the game thread's graceful stop, which runs the
/// save-all path `main` already wires; under systemd a "restart" is the same
/// stop with the service manager bringing the process back.
pub(super) fn admin_server_shutdown(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    restart: bool,
) {
    let Some(val) = full.get(if restart { 21 } else { 22 }..) else {
        send_shutdown_form(world, client_id);
        return;
    };
    if !is_numeric(val) {
        send_message(
            world,
            client_id,
            if restart {
                "Usage: //server_restart <seconds>"
            } else {
                "Usage: //server_shutdown <seconds>"
            },
        );
        send_shutdown_form(world, client_id);
        return;
    }
    // `Integer.parseInt` past `i32` throws out of the handler: nothing.
    let Ok(seconds) = val.parse::<i32>() else {
        return;
    };
    tracing::warn!(
        "GM: {}({object_id}) issued shutdown command. {} in {seconds} seconds!",
        player_name_or_empty(world, object_id),
        if restart {
            "restarting"
        } else {
            "shutting down"
        }
    );
    begin_shutdown(world, seconds, restart);
}

/// `AdminShutdown.sendHtmlForm` — `shutdown.htm` with the player count and
/// the game clock (`h:mm a`). Java's `%used%` is the JVM heap in use, which
/// has no counterpart here.
fn send_shutdown_form(world: &World, client_id: u32) {
    let t = crate::game_loop::upkeep::game_time::game_time_minutes();
    let (h, m) = (t / 60, t % 60);
    let (h12, ampm) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    let count = world.in_game_player_oids().count() + world.offline_traders.len();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "shutdown.htm",
        &[
            ("count", count.to_string()),
            ("used", "N/A".to_string()),
            ("time", format!("{h12}:{m:02} {ampm}")),
        ],
    );
}

/// `Shutdown.startShutdown(null, seconds, restart)` — the countdown itself,
/// shared by `//server_shutdown`, the scheduled restart and the watchdog, so
/// all three announce alike and all three are cancelled by `//server_abort`.
///
/// Java announces the start once: `startShutdown` itself for a count that is
/// not one of the marks, the countdown's first beat for one that is. Either
/// way one message, now, which is what this sends.
///
/// A countdown started over a running one replaces it (Java aborts the old
/// counter thread). The old chain's beats carry the old deadline and die on
/// it; one started in the same tick for the same length keeps the chain it
/// already has rather than running two.
pub(crate) fn begin_shutdown(world: &mut World, seconds: i32, restart: bool) {
    let secs = seconds.max(0) as u64;
    let deadline = world.tick + secs * 10;
    let same_chain = world.pending_shutdown.is_some_and(|(d, _)| d == deadline);
    world.pending_shutdown = Some((deadline, restart));
    // `startShutdown(0)` still says "0 sec" (0 is not a mark), but the
    // countdown loop, which is what lists the server as down, never runs.
    send_server_quit(world, secs);
    if secs > 0 {
        close_logins_near_the_end(world, secs);
    }
    if !same_chain {
        schedule_shutdown_tick(world);
    }
}

/// `//server_abort` — cancel a running countdown (Java `Shutdown.abort`):
/// "Server aborts shutting down|restarting and continues normal operation!"
/// as an announcement, and the listing back from "down".
///
/// **J, fixed:** Java's countdown restores `STATUS_GM_ONLY` or `STATUS_AUTO`
/// by `ServerGMOnly`, and then `run()`'s `ABORT` case sets `STATUS_AUTO`
/// unconditionally, so aborting a countdown on a GM-only server opened it to
/// everyone (even an abort before the last minute, when nothing had changed).
/// Only the restore is kept.
pub(super) fn admin_server_abort(world: &mut World, object_id: i32) {
    use crate::loginlink::status;
    // Java's `abort` with no counter running only logs.
    let Some((_, restart)) = world.pending_shutdown.take() else {
        return;
    };
    tracing::warn!(
        "GM: {}({object_id}) issued shutdown ABORT. {} has been stopped!",
        player_name_or_empty(world, object_id),
        if restart {
            "restarting"
        } else {
            "shutting down"
        }
    );
    if world.login.server_status == status::STATUS_DOWN {
        let back = if world.cfg.general.server_gm_only {
            status::STATUS_GM_ONLY
        } else {
            status::STATUS_AUTO
        };
        set_server_status(world, back);
    }
    crate::game_loop::helpers::announce_to_all_online(
        world,
        &format!(
            "Server aborts {} and continues normal operation!",
            if restart {
                "restarting"
            } else {
                "shutting down"
            }
        ),
    );
}

/// Schedule the next countdown beat: the next Java announce mark, or the
/// deadline itself.
fn schedule_shutdown_tick(world: &mut World) {
    let Some((deadline, _)) = world.pending_shutdown else {
        return;
    };
    let remaining = deadline.saturating_sub(world.tick) / 10;
    let next_mark = SHUTDOWN_MARKS
        .iter()
        .copied()
        .find(|&m| m < remaining)
        .unwrap_or(0);
    let fire_at = deadline.saturating_sub(next_mark * 10).max(world.tick + 1);
    world.scheduler.schedule(
        fire_at,
        crate::scheduler::ScheduledTask::ServerShutdownTick { deadline },
    );
}

/// The countdown beat — announce the mark, or stop the server at 0. Java says
/// nothing at 0: the last line players see is the 1-second warning.
pub(crate) fn server_shutdown_tick(world: &mut World, beat_deadline: u64) {
    let Some((deadline, restart)) = world.pending_shutdown else {
        return; // aborted — stale beat
    };
    if deadline != beat_deadline {
        return; // a replaced countdown's beat
    }
    if world.tick >= deadline {
        if let Some(signal) = &world.shutdown_signal {
            signal.request();
        }
        tracing::info!(
            "GM {} requested — stopping the game thread (save-all runs on exit).",
            if restart { "restart" } else { "shutdown" }
        );
        return;
    }
    let remaining = deadline.saturating_sub(world.tick) / 10;
    send_server_quit(world, remaining);
    close_logins_near_the_end(world, remaining);
    schedule_shutdown_tick(world);
}

/// Push login-server attributes and remember the ones `//server_login`'s
/// page reads back (Java keeps them on `LoginServerThread`).
fn push_server_status(world: &mut World, attrs: Vec<(i32, i32)>) {
    use crate::loginlink::{LoginLinkCommand, status};
    for &(attr, value) in &attrs {
        match attr {
            status::SERVER_LIST_STATUS => {
                world.login.server_status = value;
                // `GeneralConfig.SERVER_GMONLY`: what a cancelled shutdown
                // later lists the server as.
                world.cfg.general.server_gm_only = value == status::STATUS_GM_ONLY;
            }
            status::MAX_PLAYERS => world.login.max_players = value,
            _ => {}
        }
    }
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::ServerStatus { attrs });
}

/// `AdminLogin`'s `//server_gm_only` and `//server_all`.
pub(super) fn admin_server_gm_only(world: &mut World, client_id: u32, gm_only: bool) {
    use crate::loginlink::status;
    let value = if gm_only {
        status::STATUS_GM_ONLY
    } else {
        status::STATUS_AUTO
    };
    push_server_status(world, vec![(status::SERVER_LIST_STATUS, value)]);
    send_message(
        world,
        client_id,
        if gm_only {
            "Server is now GM only"
        } else {
            "Server is not GM only anymore"
        },
    );
    admin_server_login(world, client_id);
}

/// `AdminLogin`'s `//server_max_player <n>`.
pub(super) fn admin_server_max_player(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(number) = args.first() else {
        send_message(world, client_id, "Format is server_max_player <max>");
        return;
    };
    let Ok(n) = number.parse::<i32>() else {
        send_message(world, client_id, "Max players must be a number.");
        return;
    };
    push_server_status(world, vec![(crate::loginlink::status::MAX_PLAYERS, n)]);
    send_message(world, client_id, &format!("maxPlayer set to {number}"));
    admin_server_login(world, client_id);
}

/// `AdminLogin`'s `//server_list_type <n | name…>` — a number is the bitmask,
/// otherwise the words are `ServerConfig.getServerTypeId`'s.
pub(super) fn admin_server_list_type(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        send_message(
            world,
            client_id,
            "Format is server_list_type <normal/relax/test/nolabel/restricted/event/free>",
        );
        return;
    }
    let new_type = args[0]
        .parse::<i32>()
        .unwrap_or_else(|_| crate::config::server::parse_server_type(&args.join(",")));
    if world.cfg.server.server_list_type != new_type {
        world.cfg.server.server_list_type = new_type;
        push_server_status(
            world,
            vec![(crate::loginlink::status::SERVER_TYPE, new_type)],
        );
        send_message(
            world,
            client_id,
            &format!("Server Type changed to {}", server_type_name(new_type)),
        );
    } else {
        send_message(
            world,
            client_id,
            &format!("Server Type is already {}", server_type_name(new_type)),
        );
    }
    admin_server_login(world, client_id);
}

/// `AdminLogin`'s `//server_list_age <n>`.
///
/// **J, fixed:** Java compares against `SERVER_LIST_AGE` but then writes the
/// age into `SERVER_LIST_TYPE`, so the listing type was clobbered and every
/// later run of the same age said "changed" again. The age is stored here.
pub(super) fn admin_server_list_age(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(mode) = args.first() else {
        send_message(world, client_id, "Format is server_list_age <number>");
        return;
    };
    let Ok(age) = mode.parse::<i32>() else {
        send_message(world, client_id, "Age must be a number");
        return;
    };
    if world.cfg.server.server_list_age != age {
        world.cfg.server.server_list_age = age;
        push_server_status(world, vec![(crate::loginlink::status::SERVER_AGE, age)]);
        send_message(world, client_id, &format!("Server Age changed to {age}"));
    } else {
        send_message(world, client_id, &format!("Server Age is already {age}"));
    }
    admin_server_login(world, client_id);
}

/// `AdminLogin.showMainPage` — `//server_login`, the Server Management Menu.
/// `data/html/admin/login.htm` is the page the five `//server_*` commands
/// above are buttons on; without this it was a file nothing served.
pub(super) fn admin_server_login(world: &World, client_id: u32) {
    use crate::loginlink::status;
    // `ServerStatus.STATUS_STRING[_status]`.
    let status_name = match world.login.server_status {
        status::STATUS_AUTO => "Auto",
        1 => "Good",
        2 => "Normal",
        3 => "Full",
        4 => "Down",
        status::STATUS_GM_ONLY => "Gm Only",
        _ => "",
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "login.htm",
        &[
            (
                "server_name",
                world.login.server_name.clone().unwrap_or_default(),
            ),
            ("status", status_name.to_string()),
            ("clock", server_type_name(world.cfg.server.server_list_type)),
            ("brackets", world.cfg.server.server_list_bracket.to_string()),
            ("max_players", world.login.max_players.to_string()),
        ],
    );
}

/// `AdminLogin.getServerTypeName` — the `ServerListType` bitmask spelled out,
/// `+`-joined in bit order.
fn server_type_name(server_type: i32) -> String {
    const NAMES: [(i32, &str); 7] = [
        (0x01, "Normal"),
        (0x02, "Relax"),
        (0x04, "Test"),
        (0x08, "NoLabel"),
        (0x10, "Restricted"),
        (0x20, "Event"),
        (0x40, "Free"),
    ];
    NAMES
        .iter()
        .filter(|(bit, _)| server_type & bit != 0)
        .map(|(_, name)| *name)
        .collect::<Vec<_>>()
        .join("+")
}
