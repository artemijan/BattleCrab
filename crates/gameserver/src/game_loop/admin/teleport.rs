//! Movement commands, ported against Java: `AdminTeleport`, `AdminGmSpeed` and
//! `AdminSuperHaste`.
//!
//! **`AdminTeleport` is one if-chain over the raw command.** Java picks the
//! handler by the first token and then walks `equals`/`startsWith` arms in a
//! fixed order, cutting arguments with `command.substring(n)`. The order is
//! behaviour: `//teleport_to_character` is an exact `equals` near the top, so
//! with any argument it misses that arm, skips `startsWith("admin_teleport_character")`
//! (a different word) and lands on the coordinate teleport's
//! `startsWith("admin_teleport")`, which answers "Wrong coordinates!". The same
//! arm catches a bare `//teleportto`, because the name arm wants the trailing
//! space. [`admin_teleport`] walks the chain in Java's order, and every
//! `substring(n)` is `full.get(n..)` (a `None` is the
//! `StringIndexOutOfBoundsException` Java catches).
//!
//! Java's quirks, kept as written:
//!
//! - **`//teleport_character <x> <y> <z>` never teleports.** The coordinate
//!   form calls `teleportCharacter(player, loc, null)`, whose first statement
//!   is `activeChar.sendSysMessage(...)` on that `null`. The NPE escapes the
//!   handler, so after the target guards (`INVALID_TARGET`,
//!   `YOU_CANNOT_USE_THIS_ON_YOURSELF`) nothing happens. Only the bare
//!   command's `substring(25)` failure answers anything ("Wrong or no
//!   Coordinates given." plus the Teleport Character window).
//! - **A bare `//teleto` (or any word but the three mode words) does
//!   nothing.** No arm matches it: `admin_teleto` is not
//!   `startsWith("admin_teleport")`.
//! - **An unknown `//go` direction still "teleports"** to the GM's own spot and
//!   reopens `move.htm`. The `if` ladder has no `else`.
//! - **`//recall` wants exactly one argument.** `split(" ")` keeps the empty
//!   strings between doubled spaces, so `//recall  name` is the usage line. A
//!   name nobody is playing goes to the database
//!   (`UPDATE characters SET x, y, z WHERE char_name`), and the GM is told the
//!   update count's outcome.
//!
//! Port gaps: teleports keep the mover's own heading where Java adopts the
//! destination's (`teleportToCharacter` lands facing the way the player
//! faces). The old spawn line of a `//recall_npc`'d static NPC stays in its
//! file until the AdminDelete audit ports `SpawnData.deleteSpawn`.

use super::guard::{self, Guard, OrReject};
use super::moderation::world_player;
use crate::enums::{AdminTeleportType, Race};
use crate::game_loop::combat::death::{teleport_player, teleport_player_scattered};
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{
    self, client_for_player, instance_of, java_double, object_name, player_name_or_empty,
    send_message, send_sm_bare_to_client, send_sys_message, send_to_client,
};
use crate::game_loop::npc;
use crate::game_loop::npc::minions::MinionOf;
use crate::game_loop::npc::spawn_table;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::{instances, position};
use crate::model::Player;
use crate::model::components::stats::{Speeds, Vitals};
use crate::model::npc::Npc;
use crate::model::spawn_table::RuntimeSpawn;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// `AdminTeleport.onCommand` — the whole if-chain, in Java's order.
pub(super) fn admin_teleport(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    match full {
        "admin_instant_move" => {
            send_sys_message(
                world,
                client_id,
                "Instant move ready. Click where you want to go.",
            );
            set_tele_mode(world, object_id, AdminTeleportType::Demonic);
        }
        "admin_teleto sayune" => {
            send_sys_message(
                world,
                client_id,
                "Sayune move ready. Click where you want to go.",
            );
            set_tele_mode(world, object_id, AdminTeleportType::Sayune);
        }
        "admin_teleto charge" => {
            send_sys_message(
                world,
                client_id,
                "Charge move ready. Click where you want to go.",
            );
            set_tele_mode(world, object_id, AdminTeleportType::Charge);
        }
        "admin_teleto end" => set_tele_mode(world, object_id, AdminTeleportType::Normal),
        "admin_show_moves" => super::menu::show_admin_html(world, client_id, "teleports.htm"),
        "admin_show_moves_other" => {
            super::menu::show_admin_html(world, client_id, "teleports/OtherLocations.htm")
        }
        "admin_show_teleport" => show_teleport_char_window(world, client_id, object_id),
        "admin_recall_npc" => recall_npc(world, client_id, object_id),
        "admin_teleport_to_character" => {
            let target = target::current(world, object_id);
            teleport_to_character(world, client_id, object_id, target);
        }
        _ if full.starts_with("admin_walk") => walk(world, client_id, object_id, full),
        _ if full.starts_with("admin_move_to") => match full.get(14..) {
            None => super::menu::show_admin_html(world, client_id, "teleports.htm"),
            Some(val) => move_to(world, client_id, object_id, val),
        },
        _ if full.starts_with("admin_teleport_character") => match full.get(25..) {
            None => {
                send_sys_message(world, client_id, "Wrong or no Coordinates given.");
                show_teleport_char_window(world, client_id, object_id);
            }
            Some(_) => teleport_character_guards(world, client_id, object_id),
        },
        _ if full.starts_with("admin_teleportto ") => {
            let player = full.get(17..).and_then(|name| world_player(world, name));
            teleport_to_character(world, client_id, object_id, player);
        }
        _ if full.starts_with("admin_teleport") => {
            if !teleport_coords(world, object_id, full) {
                send_sys_message(world, client_id, "Wrong coordinates!");
            }
        }
        _ if full.starts_with("admin_recall ") => recall(world, client_id, object_id, full),
        "admin_tele" => super::menu::show_admin_html(world, client_id, "move.htm"),
        _ if full.starts_with("admin_go") => {
            if !go(world, client_id, object_id, full) {
                send_sys_message(
                    world,
                    client_id,
                    "Usage: //go<north|south|east|west|up|down> [offset] (default 150)",
                );
            }
        }
        _ if full.starts_with("admin_sendhome") => sendhome(world, client_id, object_id, full),
        _ => {}
    }
}

fn set_tele_mode(world: &mut World, object_id: i32, mode: AdminTeleportType) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.tele_mode = mode;
    }
}

/// `teleToLocation(loc, randomOffset, instance)` for the player `subject`:
/// change instance worlds when `instance` is not the one they stand in (0 is
/// the open world, Java's `null`), then land, scattered when Java asks for the
/// random offset.
fn tele_to(world: &mut World, subject: i32, loc: (i32, i32, i32), scattered: bool, instance: i32) {
    if instance_of(world, subject) != instance {
        instances::leave(world, subject);
        if instance != 0 {
            instances::enter_at(world, subject, instance, None);
        }
    }
    if scattered {
        teleport_player_scattered(world, subject, loc.0, loc.1, loc.2);
    } else {
        teleport_player(world, subject, loc.0, loc.1, loc.2);
    }
}

/// `admin_walk`: `substring(11)` and three `Integer.parseInt`s, every failure
/// swallowed by an empty `catch`.
fn walk(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(val) = full.get(11..) else {
        return;
    };
    let mut st = val.split_whitespace();
    let mut next = || st.next().and_then(|t| t.parse::<i32>().ok());
    let (Some(x), Some(y), Some(z)) = (next(), next(), next()) else {
        return;
    };
    let Some(cur) = position::maybe_position(world, object_id) else {
        return;
    };
    position::intention_move_to(world, client_id, object_id, cur, (x, y, z));
}

/// `teleportTo(activeChar, val)` under `admin_move_to`'s catches. Tokens are
/// read one at a time, so a bad `x` is the usage line even when `y` is
/// missing: a missing token is `teleportTo`'s own `NoSuchElementException`,
/// a bad number escapes it to the outer `NumberFormatException`.
fn move_to(world: &mut World, client_id: u32, object_id: i32, val: &str) {
    let mut st = val.split_whitespace();
    let mut coords = [0i32; 3];
    for slot in &mut coords {
        let Some(token) = st.next() else {
            send_sys_message(world, client_id, "Wrong or no Coordinates given.");
            return;
        };
        let Ok(v) = token.parse::<i32>() else {
            send_sys_message(world, client_id, "Usage: //move_to <x> <y> <z>");
            super::menu::show_admin_html(world, client_id, "teleports.htm");
            return;
        };
        *slot = v;
    }
    teleport_player(world, object_id, coords[0], coords[1], coords[2]);
    send_sys_message(
        world,
        client_id,
        &format!("You have been teleported to {val}"),
    );
}

/// `teleportCharacter(activeChar, coords)` up to the point where Java's
/// `teleportCharacter(player, loc, null)` throws (see the module doc): only
/// the two target guards are observable.
fn teleport_character_guards(world: &mut World, client_id: u32, object_id: i32) {
    let Some(player) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if player == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    }
}

/// `admin_teleport`: `StringTokenizer(command, " ")`, `(int) Float.parseFloat`
/// for each coordinate, and the geodata height at `z = 10000` when no `z` is
/// given. Any failure is the caller's "Wrong coordinates!".
fn teleport_coords(world: &mut World, object_id: i32, full: &str) -> bool {
    let tokens: Vec<&str> = full.split(' ').filter(|t| !t.is_empty()).skip(1).collect();
    let parse = |i: usize| {
        tokens
            .get(i)
            .and_then(|t| super::editchar::java_parse_double(t))
            .map(|v| v as f32 as i32)
    };
    let (Some(x), Some(y)) = (parse(0), parse(1)) else {
        return false;
    };
    let z = if tokens.len() > 2 {
        let Some(z) = parse(2) else {
            return false;
        };
        z
    } else {
        world.geo.get_height(x, y, 10000)
    };
    teleport_player(world, object_id, x, y, z);
    true
}

/// `admin_recall `: `command.split(" ")` must give exactly two parts. Java's
/// `split` drops trailing empty strings but keeps the inner ones.
fn recall(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut param: Vec<&str> = full.split(' ').collect();
    while param.last().is_some_and(|p| p.is_empty()) {
        param.pop();
    }
    if param.len() != 2 {
        send_sys_message(world, client_id, "Usage: //recall <playername>");
        return;
    }
    let name = param[1];
    match world_player(world, name) {
        Some(player) => recall_player(world, client_id, object_id, player),
        None => change_character_position(world, client_id, object_id, name),
    }
}

/// `teleportCharacter(player, activeChar.getLocation(), activeChar)`.
fn recall_player(world: &mut World, client_id: u32, gm: i32, player: i32) {
    let name = player_name_or_empty(world, player);
    let jailed = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.jailed);
    if jailed {
        send_sys_message(
            world,
            client_id,
            &format!("Sorry, player {name} is in Jail."),
        );
        return;
    }
    send_sys_message(world, client_id, &format!("You have recalled {name}"));
    if let Some(player_client) = client_for_player(world, player) {
        send_message(world, player_client, "Admin is teleporting you.");
    }
    let Some(loc) = position::maybe_position(world, gm).map(|p| (p.x, p.y, p.z)) else {
        return;
    };
    let instance = instance_of(world, gm);
    tele_to(world, player, loc, true, instance);
}

/// `changeCharacterPosition`: the offline half of `//recall`. The GM's
/// coordinates are read now; the answer arrives with the update count.
fn change_character_position(world: &mut World, client_id: u32, gm: i32, name: &str) {
    let Some(pos) = position::maybe_position(world, gm) else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::SetOfflinePosition {
        client_id,
        char_name: name.to_string(),
        x: pos.x,
        y: pos.y,
        z: pos.z,
    });
}

/// The DB thread's answer to [`change_character_position`]: Java's three
/// lines, `None` being the `SQLException` branch.
pub(crate) fn offline_position_set(
    world: &mut World,
    client_id: u32,
    name: &str,
    (x, y, z): (i32, i32, i32),
    updated: Option<u64>,
) {
    let text = match updated {
        None => "SQLException while changing offline character's position".to_string(),
        Some(0) => "Character not found or position unaltered.".to_string(),
        Some(_) => format!("Player's [{name}] position is now set to ({x},{y},{z})."),
    };
    send_sys_message(world, client_id, &text);
}

/// `teleportToCharacter(activeChar, target)`: the GM jumps to a player,
/// scattered, into that player's instance.
fn teleport_to_character(world: &mut World, client_id: u32, gm: i32, target: Option<i32>) {
    let Some(player) = target.filter(|t| world.objects.has_component::<Player>(t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if player == gm {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
        return;
    }
    let Some(loc) = position::maybe_position(world, player).map(|p| (p.x, p.y, p.z)) else {
        return;
    };
    let instance = instance_of(world, player);
    tele_to(world, gm, loc, true, instance);
    let name = player_name_or_empty(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("You have teleported to character {name}."),
    );
}

/// `admin_go*`: `substring(8)` is the direction and an optional
/// `Integer.parseInt` offset. Any failure answers the usage line (`false`).
fn go(world: &mut World, client_id: u32, object_id: i32, full: &str) -> bool {
    let Some(mut pos) = position::maybe_position(world, object_id) else {
        return true;
    };
    let Some(val) = full.get(8..) else {
        return false;
    };
    let mut st = val.split_whitespace();
    let Some(dir) = st.next() else {
        return false;
    };
    let offset = match st.next() {
        None => 150,
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
    };
    match dir {
        "east" => pos.x += offset,
        "west" => pos.x -= offset,
        "north" => pos.y -= offset,
        "south" => pos.y += offset,
        "up" => pos.z += offset,
        "down" => pos.z -= offset,
        _ => {}
    }
    teleport_player(world, object_id, pos.x, pos.y, pos.z);
    super::menu::show_admin_html(world, client_id, "move.htm");
    true
}

/// `admin_sendhome [name]`.
fn sendhome(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let tokens: Vec<&str> = full.split(' ').filter(|t| !t.is_empty()).skip(1).collect();
    match tokens.as_slice() {
        [] => match target::current_player(world, object_id) {
            Some(player) => teleport_home(world, player),
            None => send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET),
        },
        [name] => match world_player(world, name) {
            Some(player) => teleport_home(world, player),
            None => send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE),
        },
        _ => send_sys_message(world, client_id, "Usage: //sendhome <playername>"),
    }
}

/// `teleportHome`: the race's home-town region, by name, then
/// `teleToLocation(loc, true, null)`, scattered and out of any instance.
/// A region with no spawn point is Java's `null` location, which throws
/// before anything moves.
fn teleport_home(world: &mut World, player: i32) {
    let region_name = match helpers::player_race_or_human(world, player) {
        Race::Elf => "elf_town",
        Race::DarkElf => "darkelf_town",
        Race::Orc => "orc_town",
        Race::Dwarf => "dwarf_town",
        Race::Kamael => "kamael_town",
        _ => "talking_island_town",
    };
    let Some(points) = world
        .data
        .map_region
        .region_by_name(region_name)
        .map(|r| r.respawn_points.clone())
        .filter(|p| !p.is_empty())
    else {
        return;
    };
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(points.len() as i32) as usize
    } else {
        0
    };
    tele_to(world, player, points[pick], true, 0);
}

/// `showTeleportCharWindow`: the inline "Teleport Character" page
/// (`NpcHtmlMessage(0, 1)`), with the GM's own coordinates baked into the
/// "Teleport near you" button.
fn show_teleport_char_window(world: &mut World, client_id: u32, gm: i32) {
    let Some(player) = target::current_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = player_name_or_empty(world, player);
    let Some(pos) = position::maybe_position(world, gm) else {
        return;
    };
    let html = format!(
        "<html><title>Teleport Character</title><body>The character you will teleport is {name}.<br>Co-ordinate x<edit var=\"char_cord_x\" width=110>Co-ordinate y<edit var=\"char_cord_y\" width=110>Co-ordinate z<edit var=\"char_cord_z\" width=110><button value=\"Teleport\" action=\"bypass -h admin_teleport_character $char_cord_x $char_cord_y $char_cord_z\" width=60 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><button value=\"Teleport near you\" action=\"bypass -h admin_teleport_character {} {} {}\" width=115 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><center><button value=\"Back\" action=\"bypass -h admin_current_player\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>",
        pos.x, pos.y, pos.z
    );
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &html),
    );
}

/// `recallNPC`. An ordinary NPC (not a minion, raid or grand boss) is deleted
/// and re-created at the GM, in the GM's instance, and the GM is told
/// "Created X on <old object id>.". A raid boss is moved the same way with
/// its HP and MP carried over and its `npc_respawns` row rewritten, silently.
/// Everything else, a grand boss included, is `INVALID_TARGET`.
fn recall_npc(world: &mut World, client_id: u32, gm: i32) {
    let result = recall_npc_inner(world, client_id, gm);
    guard::finish(world, client_id, result);
}

fn recall_npc_inner(world: &mut World, client_id: u32, gm: i32) -> Guard<()> {
    let target = target::current_npc(world, gm).or_sm(sm_ids::INVALID_TARGET)?;
    let npc_id = world
        .objects
        .get_component::<Npc>(&target)
        .map_or(0, |n| n.npc_id);
    let type_name = world
        .data
        .npc_data
        .get(npc_id)
        .map(|t| t.type_name.clone())
        .unwrap_or_default();
    let raid = type_name == "RaidBoss";
    if !raid && (type_name == "GrandBoss" || world.objects.has_component::<MinionOf>(&target)) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return Ok(());
    }
    let gm_pos = position::maybe_position(world, gm).or_silent()?;
    let instance = instance_of(world, gm);
    if raid {
        let vitals = world
            .objects
            .get_component::<Vitals>(&target)
            .map(|v| (v.cur_hp, v.cur_mp));
        npc::despawn_npc_by_oid(world, target);
        let spawned = npc::spawn_npc_at_in(
            world,
            npc_id,
            gm_pos.x,
            gm_pos.y,
            gm_pos.z,
            gm_pos.heading,
            instance,
        )
        .or_silent()?;
        npc::introduce_npc(world, spawned);
        if let (Some((hp, mp)), Some(v)) =
            (vitals, world.objects.get_component_mut::<Vitals>(&spawned))
        {
            v.cur_hp = hp;
            v.cur_mp = mp;
        }
        crate::game_loop::boss_respawn::persist_alive(world, npc_id, spawned);
        return Ok(());
    }
    // `respawnTime = spawn.getRespawnDelay() / 1000`, then `deleteMe`,
    // `stopRespawn` and `deleteSpawn` on the old spawn.
    let old_spawn = spawn_table::spawn_of(world, target);
    let respawn_secs = match old_spawn.and_then(|id| world.spawn_table.spawns.get(&id)) {
        Some(s) => (s.respawn_delay_ms() / 1000) as i32,
        None => world
            .objects
            .get_component::<Npc>(&target)
            .map_or(0, |n| n.respawn_secs),
    };
    npc::despawn_npc_by_oid(world, target);
    if let Some(id) = old_spawn {
        spawn_table::stop_respawn(world, id);
        spawn_table::remove_spawn(world, id);
    }
    let mut spawn = RuntimeSpawn::new(
        npc_id,
        (gm_pos.x, gm_pos.y, gm_pos.z),
        gm_pos.heading,
        1,
        respawn_secs,
    );
    spawn.instance_id = instance;
    let sid = spawn_table::add_new_spawn(world, spawn);
    spawn_table::init(world, sid);
    if respawn_secs <= 0 {
        spawn_table::stop_respawn(world, sid);
    }
    let name = npc::npc_template_name(world, npc_id);
    send_sys_message(world, client_id, &format!("Created {name} on {target}."));
    Ok(())
}

/// `AdminMenu`'s `admin_recall_char_menu <name>` — still the pre-audit
/// shape (name or target, straight to the GM) until the AdminMenu batch.
pub(super) fn admin_recall_char_menu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let result = recall_char_menu(world, object_id, args);
    guard::finish(world, client_id, result);
}

fn recall_char_menu(world: &mut World, object_id: i32, args: &[&str]) -> Guard<()> {
    let target = match args.first() {
        Some(name) => super::find_online_player(world, name),
        None => target::current_player(world, object_id),
    }
    .or_msg("Usage: //recall <player name>")?;
    crate::game_loop::combat::death::teleport_to_object(world, target, object_id);
    Ok(())
}

/// `AdminMenu`'s `admin_goto_char_menu <name>` — the "Go To" button on
/// `charinfo.htm` / `char_menu.htm` / `charmanage.htm`, which passes the already
/// chosen character's name (`%name%` / `$qbox`). Java resolves that name via
/// `World.getPlayer(name)` and never consults the GM's target; only the
/// empty-name case (blank QuickBox) falls back to the current target. Mirrors
/// Java `AdminMenu.teleportToCharacter`: a non-player resolves to
/// `INVALID_TARGET`, self to `YOU_CANNOT_USE_THIS_ON_YOURSELF`, otherwise
/// teleport + confirmation, and in the latter two cases the char-manage page is
/// reopened (`showMainPage`).
pub(super) fn admin_goto_char(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let result = goto_char(world, client_id, object_id, args);
    // Java `showMainPage` runs on every path *except* the unresolved-target
    // one, which returns straight out.
    let reached_tail = result.is_ok();
    guard::finish(world, client_id, result);
    if reached_tail {
        super::menu::show_admin_html(world, client_id, "charmanage.htm");
    }
}

fn goto_char(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    let target = match args.first() {
        Some(name) => super::find_online_player(world, name),
        None => target::current_player(world, object_id),
    }
    .or_sm(sm_ids::INVALID_TARGET)?;
    if target == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    } else if crate::game_loop::combat::death::teleport_to_object(world, object_id, target) {
        let name = player_name_or_empty(world, target);
        send_sys_message(
            world,
            client_id,
            &format!("You're teleporting yourself to character {name}"),
        );
    }
    Ok(())
}

/// `AdminGmSpeed`'s `//gmspeed <0..10>` — scale a creature's movement speed.
///
/// **The argument is an outright multiplier, not a boost**, despite Java
/// naming it `runSpeedBoost`: it goes in through `addFixedValue(base * boost)`,
/// and a fixed value overrides the finalized stat. So `//gmspeed 1` is a
/// no-op and `0` removes the override. The 0..=10 clamp is Java's own custom
/// one; a `NaN` passes it (both comparisons are false), removes the override
/// and reports `[NaN0]%`.
///
/// The target is any creature; anything else falls back to the GM.
/// `UseSuperHasteAsGMSpeed` forwards the token to `//superhaste` instead.
pub(super) fn admin_gmspeed(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split_whitespace();
    if st.next() != Some("admin_gmspeed") {
        return;
    }
    let Some(token) = st.next() else {
        send_sys_message(world, client_id, "//gmspeed [0...10]");
        return;
    };
    if world.cfg.general.use_super_haste_as_gm_speed {
        admin_superhaste(
            world,
            client_id,
            object_id,
            &format!("admin_superhaste {token}"),
        );
        return;
    }
    let Some(boost) =
        super::editchar::java_parse_double(token).filter(|b| !(*b < 0.0 || *b > 10.0))
    else {
        send_sys_message(world, client_id, "//gmspeed [0...10]");
        return;
    };
    let target = target::current(world, object_id)
        .filter(|oid| super::editchar::is_creature(world, *oid))
        .unwrap_or(object_id);
    if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&target) {
        speeds.move_multiplier = if boost > 0.0 { boost } else { 1.0 };
    }
    if world.objects.has_component::<Player>(&target) {
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    } else {
        npc::broadcast_npc_info(world, target);
    }
    let name = object_name(world, target);
    send_sys_message(
        world,
        client_id,
        &format!("[{name}] speed is [{}0]% fast.", java_double(boost * 100.0)),
    );
}

/// The super-haste skill (`AdminSuperHaste.SUPER_HASTE_ID`).
const SUPER_HASTE_ID: i32 = 7029;

/// `AdminSuperHaste` — `//superhaste|speed <level> [seconds]` and the `_menu`
/// forms. Any parse failure, a missing level skill included (Java's NPE lands
/// in the same `catch`), answers the usage line by `sendMessage`. The old
/// effect is stopped first whatever the level, so a level outside 1..=4 only
/// stops it.
pub(super) fn admin_superhaste(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split_whitespace();
    match st.next() {
        Some("admin_superhaste" | "admin_speed") => {
            if superhaste(world, object_id, &mut st).is_none() {
                send_message(
                    world,
                    client_id,
                    "Usage: //superhaste <Effect level (0-4)> <Time in seconds>",
                );
            }
        }
        Some("admin_superhaste_menu" | "admin_speed_menu") => {
            super::menu::show_admin_html(world, client_id, "gm_menu.htm")
        }
        _ => {}
    }
}

fn superhaste<'a>(
    world: &mut World,
    object_id: i32,
    st: &mut impl Iterator<Item = &'a str>,
) -> Option<()> {
    let val = st.next()?.parse::<i32>().ok()?;
    crate::game_loop::skills::effects::handle_buff_expire(world, object_id, SUPER_HASTE_ID);
    if (1..=4).contains(&val) {
        let time = match st.next() {
            Some(t) => t.parse::<i32>().ok()?,
            None => 0,
        };
        let skill = skill_by_id(world, SUPER_HASTE_ID, val)?;
        crate::game_loop::skills::effects::apply_skill_effects_timed(
            world,
            object_id,
            object_id,
            &skill,
            Some(time),
        );
    }
    Some(())
}
