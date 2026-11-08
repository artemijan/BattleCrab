//! World-feature commands — `AdminDoorControl` (open/close doors),
//! `AdminZone`/`AdminZones` (zone inspection), `AdminShop` (`//buy`/`//gmshop`),
//! `AdminClan`'s `//clan_info`, `AdminGeodata`'s read-only queries and
//! `AdminPathNode`'s `//path_find`. The geodata *editor* half lives in
//! [`super::geo_editor`].
//!
//! `AdminFence` needs a spawnable-fence runtime the server has not ported;
//! quest-script reload / clan leadership ops / pledge editing likewise need
//! systems (script engine, clan mutation) that are only partially present, so
//! those siblings stay on the not-implemented path.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::helpers::send_sys_message;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::npc::doors;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::space::ZoneFlags;

use crate::model::door::Door;
use crate::network::trade;
use crate::world::World;

/// `Inventory.ADENA_ID` — Java's zone visualiser drops adena as its marker.
use crate::data::item_data::ADENA_ID;
use crate::game_loop::combat::target;
use crate::game_loop::space::position;

/// `AdminDoorControl.onCommand`. Java wraps the whole body in a `catch`
/// that only logs, so a bad or doubled-space door id does nothing and says
/// nothing; `//openall`/`//closeall` are silent too, and only the exact
/// commands count (`//openall x` does nothing). The id is the command past
/// its 11th (`//close`: 12th) character.
pub(super) fn admin_door_control(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if let Some(rest) = full.strip_prefix("admin_open ") {
        if let Ok(door_id) = rest.parse::<i32>() {
            doors::open_close_by_door_id(world, door_id, true);
        }
    } else if let Some(rest) = full.strip_prefix("admin_close ") {
        if let Ok(door_id) = rest.parse::<i32>() {
            doors::open_close_by_door_id(world, door_id, false);
        }
    } else if full == "admin_closeall" || full == "admin_openall" {
        let open = full == "admin_openall";
        let door_oids: Vec<i32> = world.door_regions.values().flatten().copied().collect();
        for oid in door_oids {
            toggle(world, oid, open);
        }
    } else if full == "admin_open" || full == "admin_close" {
        match target::current(world, gm).filter(|oid| world.objects.has_component::<Door>(oid)) {
            Some(door) => toggle(world, door, full == "admin_open"),
            None => send_sys_message(world, client_id, "Incorrect target."),
        }
    } else if full.contains("admin_showdoors") {
        super::debug_draw::admin_showdoors(world, client_id, gm, full);
    }
}

fn toggle(world: &mut World, door_oid: i32, open: bool) {
    if open {
        doors::open_door(world, door_oid);
    } else {
        doors::close_door(world, door_oid);
    }
}

/// `AdminZone`/`AdminZones`'s `//zones` / `//zone_check` — report which zones the
/// GM currently stands in (Java opens a map-region HTML; text here).
pub(super) fn admin_zones(world: &mut World, client_id: u32, object_id: i32) {
    let mask = world
        .objects
        .get_component::<ZoneFlags>(&object_id)
        .map_or(0, |z| z.mask);
    let mut names = Vec::new();
    for (kind, label) in [
        (ZoneKind::Peace, "Peace"),
        (ZoneKind::Water, "Water"),
        (ZoneKind::NoRestart, "NoRestart"),
        (ZoneKind::Pvp, "PvP"),
    ] {
        if mask & kind.bit() != 0 {
            names.push(label);
        }
    }
    send_sys_message(world, client_id, "=== Zones here ===");
    send_sys_message(
        world,
        client_id,
        &if names.is_empty() {
            "None".to_string()
        } else {
            names.join(", ")
        },
    );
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

    let mut points: Vec<(i32, i32)> = Vec::new();
    if arg.eq_ignore_ascii_case("all") {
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
        let Some(form) = form else {
            send_sys_message(world, client_id, &format!("No zone with id {zone_id}."));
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
    send_sys_message(
        world,
        client_id,
        &format!("{} zone markers dropped.", world.zone_debug_items.len()),
    );
}

/// `//zone_visual_clear` → `ZoneManager.clearDebugItems()`: every marker this
/// GM session dropped decays.
pub(super) fn admin_zone_visual_clear(world: &mut World, client_id: u32) {
    let markers = std::mem::take(&mut world.zone_debug_items);
    let count = markers.len();
    for oid in markers {
        if let Some(region) = position::region_cell_of(world, oid) {
            crate::game_loop::items::ground_items::despawn_ground_item(world, oid, region);
        }
    }
    send_sys_message(world, client_id, &format!("{count} zone markers cleared."));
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

/// `AdminShop`'s `//buy <buyListId>` — `handleBuyRequest(command.substring(10))`.
///
/// Kept from Java: the bare `//buy` is the substring's
/// `IndexOutOfBoundsException`, "Please specify buylist."; an id that doesn't
/// parse is logged and looked up as `-1`; a missing list is only an
/// `ActionFailed`. The window is a merchant's, untaxed and with no NPC check:
/// the buy tab, the sell tab and the castle tax tab.
pub(super) fn admin_buy(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(arg) = full.get(10..) else {
        send_sys_message(world, client_id, "Please specify buylist.");
        return;
    };
    let list_id = arg.parse::<i32>().unwrap_or_else(|_| {
        tracing::warn!("admin buylist failed:{arg}");
        -1
    });
    let Some(list) = world.data.buy_lists.get(list_id) else {
        tracing::warn!("no buylist with id:{list_id}");
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    let refund_items = crate::game_loop::commerce::shop::refund_items_of(world, object_id);
    let Some(inventory) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&object_id)
    else {
        return;
    };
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
            world.cfg.transmog.enabled,
        ),
    );
    crate::game_loop::commerce::shop::send_current_tax(world, client_id);
}

/// `AdminShop`'s `//multisell <id>` and `//exc_multisell <id>`:
/// `parseInt(command.substring(16 or 20).trim())`, both failures "Please
/// specify multisell list ID.", then the npc-less `separateAndSend`
/// (`inventoryOnly` for the exchange list).
pub(super) fn admin_multisell(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    inventory_only: bool,
) {
    let from = if inventory_only { 20 } else { 16 };
    let Some(list_id) = full.get(from..).and_then(|s| s.trim().parse::<i32>().ok()) else {
        send_sys_message(world, client_id, "Please specify multisell list ID.");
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

/// `AdminPathNode`'s `//path_find` — run the cell pathfinder from the GM to
/// their target and dump every node of the route, Java's `PathFinding.findPath`
/// with `playable = true`.
///
/// Kept from Java: only the exact command acts (`command.equals`), so
/// `//path_find x` does nothing.
pub(super) fn admin_path_find(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full != "admin_path_find" {
        return;
    }
    if world.path_finding < 1 {
        send_sys_message(world, client_id, "PathFinding is disabled.");
        return;
    }
    let Some(target) = target::current(world, object_id) else {
        send_sys_message(world, client_id, "No Target!");
        return;
    };
    let (Some(from), Some(to)) = (
        maybe_position(world, object_id),
        maybe_position(world, target),
    ) else {
        return;
    };
    let path = crate::geo::path::find_path(
        &world.geo,
        &world.path_cfg,
        (from.x, from.y, from.z),
        (to.x, to.y, to.z),
        true,
    );
    let Some(path) = path else {
        send_sys_message(world, client_id, "No Route!");
        return;
    };
    for (x, y, z) in path {
        send_sys_message(world, client_id, &format!("x:{x} y:{y} z:{z}"));
    }
}

// ---------------------------------------------------------------------------
// `AdminShutdown` + `AdminLogin` (category-4 sweep)
// ---------------------------------------------------------------------------

/// `AdminShutdown`'s `//server_shutdown` and `//server_restart`: the text
/// after the command word and one character (`substring(22)` and
/// `substring(21)`) must be all digits. With nothing after the command it
/// shows the form; with anything else, the usage line and the form.
pub(super) fn admin_server_shutdown(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    restart: bool,
) {
    let (word, usage) = if restart {
        ("admin_server_restart", "Usage: //server_restart <seconds>")
    } else {
        (
            "admin_server_shutdown",
            "Usage: //server_shutdown <seconds>",
        )
    };
    // `substring(len + 1)` throws past the end, which shows the form alone.
    let Some(val) = full.get(word.len() + 1..) else {
        shutdown_form(world, client_id);
        return;
    };
    if !commons::util::is_numeric(val) {
        send_sys_message(world, client_id, usage);
        shutdown_form(world, client_id);
        return;
    }
    // `Integer.parseInt` past `int` throws out of the handler.
    let Ok(seconds) = val.parse::<i32>() else {
        super::handler_exception(
            world,
            client_id,
            full,
            &format!("java.lang.NumberFormatException: For input string: \"{val}\""),
        );
        return;
    };
    let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    crate::game_loop::upkeep::shutdown::start(world, Some((&name, object_id)), seconds, restart);
}

/// `AdminShutdown.sendHtmlForm`: `shutdown.htm` with the players in the
/// world (offline traders included), the memory in use (the process's
/// resident set for the JVM's used heap) and the game time as `h:mm a`,
/// through `setFile` (a missing page is its "My Text is missing").
fn shutdown_form(world: &World, client_id: u32) {
    let t = crate::game_loop::upkeep::game_time::game_time_minutes();
    let (h, m) = (t / 60, t % 60);
    let time = format!(
        "{}:{m:02} {}",
        if h % 12 == 0 { 12 } else { h % 12 },
        if h < 12 { "AM" } else { "PM" }
    );
    super::menu::send_admin_file(
        world,
        client_id,
        "shutdown.htm",
        &[
            ("count", world.world_player_count().to_string()),
            (
                "used",
                crate::game_loop::upkeep::shutdown::process_memory_bytes().to_string(),
            ),
            ("time", time),
        ],
    );
}

/// `//server_abort`: `Shutdown.abort(player)`.
pub(super) fn admin_server_abort(world: &mut World, object_id: i32) {
    let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    crate::game_loop::upkeep::shutdown::abort(world, Some((&name, object_id)));
}

/// `AdminLogin.onCommand`.
///
/// Java's quirks, kept as written:
///
/// - **`//server_gm_only`, `//server_all` and `//server_login` act only as
///   the exact command**; the other three take anything after their name.
/// - **`//server_max_player` echoes the number as typed.**
/// - **`//server_list_type` reads a number first**, else the named types
///   (`normal`, `relax`, … as in `ServerListType`), and redraws the page
///   either way.
/// - **`//server_list_age` compares against `ServerListAge` but stores into
///   `ServerListType`**, and sends the typed age raw, not mapped to the
///   15/18 codes. `ServerListAge` never changes, so "already" only answers
///   the configured age.
pub(super) fn admin_login(world: &mut World, client_id: u32, full: &str) {
    use crate::loginlink::{LoginLinkCommand, status};
    let tokens: Vec<&str> = full.split_whitespace().collect();
    let push = |world: &World, attr: i32, value: i32| {
        let _ = world.login.link.send(LoginLinkCommand::ServerStatus {
            attrs: vec![(attr, value)],
        });
    };
    let reconfigure = |world: &World, gmonly, server_list_type, max_players| {
        let _ = world.login.link.send(LoginLinkCommand::Reconfigure {
            gmonly,
            server_list_type,
            max_players,
        });
    };
    if full == "admin_server_gm_only" || full == "admin_server_all" {
        let gm_only = full == "admin_server_gm_only";
        crate::game_loop::upkeep::shutdown::set_server_status(
            world,
            if gm_only {
                status::STATUS_GM_ONLY
            } else {
                status::STATUS_AUTO
            },
        );
        world.cfg.general.server_gm_only = gm_only;
        reconfigure(world, Some(gm_only), None, None);
        send_sys_message(
            world,
            client_id,
            if gm_only {
                "Server is now GM only"
            } else {
                "Server is not GM only anymore"
            },
        );
        admin_server_login(world, client_id);
    } else if full.starts_with("admin_server_max_player") {
        if tokens.len() > 1 {
            match tokens[1].parse::<i32>() {
                Ok(n) => {
                    push(world, status::MAX_PLAYERS, n);
                    world.login.max_players = n;
                    reconfigure(world, None, None, Some(n));
                    send_sys_message(world, client_id, &format!("maxPlayer set to {}", tokens[1]));
                    admin_server_login(world, client_id);
                }
                Err(_) => send_sys_message(world, client_id, "Max players must be a number."),
            }
        } else {
            send_sys_message(world, client_id, "Format is server_max_player <max>");
        }
    } else if full.starts_with("admin_server_list_type") {
        if tokens.len() > 1 {
            let modes: Vec<&str> = tokens[1..].iter().map(|t| t.trim()).collect();
            let new_type = modes[0]
                .parse::<i32>()
                .unwrap_or_else(|_| crate::config::server::server_type_id(&modes));
            let text = if world.cfg.server.server_list_type != new_type {
                world.cfg.server.server_list_type = new_type;
                push(world, status::SERVER_TYPE, new_type);
                reconfigure(world, None, Some(new_type), None);
                format!("Server Type changed to {}", server_type_name(new_type))
            } else {
                format!("Server Type is already {}", server_type_name(new_type))
            };
            send_sys_message(world, client_id, &text);
            admin_server_login(world, client_id);
        } else {
            send_sys_message(
                world,
                client_id,
                "Format is server_list_type <normal/relax/test/nolabel/restricted/event/free>",
            );
        }
    } else if full.starts_with("admin_server_list_age") {
        if tokens.len() > 1 {
            match tokens[1].parse::<i32>() {
                Ok(age) => {
                    let text = if world.cfg.server.server_list_age != age {
                        world.cfg.server.server_list_type = age;
                        reconfigure(world, None, Some(age), None);
                        push(world, status::SERVER_AGE, age);
                        format!("Server Age changed to {age}")
                    } else {
                        format!("Server Age is already {age}")
                    };
                    send_sys_message(world, client_id, &text);
                    admin_server_login(world, client_id);
                }
                Err(_) => send_sys_message(world, client_id, "Age must be a number"),
            }
        } else {
            send_sys_message(world, client_id, "Format is server_list_age <number>");
        }
    } else if full == "admin_server_login" {
        admin_server_login(world, client_id);
    }
}

/// `AdminLogin.showMainPage` — `//server_login`, the Server Management Menu.
/// `data/html/admin/login.htm` is the page the five `//server_*` commands
/// above are buttons on; without this it was a file nothing served.
fn admin_server_login(world: &World, client_id: u32) {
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
