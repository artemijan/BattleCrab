//! Moderation and session commands: `AdminKick`, `AdminDisconnect`,
//! `AdminGmChat`, `AdminChangeAccessLevel`, `AdminGm`, `AdminTarget`,
//! `AdminPunishment`, `AdminHwid`, `AdminRepairChar`, `AdminServerInfo`,
//! `AdminMenu`'s kick and ban buttons, and `AdminEditChar`'s IP tools.

use commons::audit;
use serde_json::json;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{
    disconnect_player, nth_arg, send_message, send_sm_bare_to_client, send_sm_to_client,
};
use crate::model::Player;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;

use super::{find_online_player, send_sys_message};

/// Java `World.getPlayers()`: every in-game player and every unattended shop.
fn world_player_oids(world: &World) -> Vec<i32> {
    world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect()
}

/// Java `World.getPlayer(name)`: case-blind, offline shops included.
fn world_player(world: &World, name: &str) -> Option<i32> {
    world_player_oids(world).into_iter().find(|oid| {
        world
            .objects
            .get_component::<Player>(oid)
            .is_some_and(|p| p.name.eq_ignore_ascii_case(name))
    })
}

/// Java `Disconnection.of(player).storeAndDeleteWith(LeaveWorld)`. An
/// unattended shop has no client to send `LeaveWorld` to and leaves the
/// world as its owner logging back in would make it.
fn disconnect(world: &mut World, oid: i32) {
    if crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid) {
        crate::game_loop::commerce::offline_trade::remove_trader(world, oid);
    } else {
        disconnect_player(world, oid);
    }
}

/// Java `String.split(" ")`: single spaces, trailing empty parts dropped.
fn java_split(text: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = text.split(' ').collect();
    while parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

/// `AdminKick`'s `//kick <name>` and `//kick_non_gm`.
///
/// Kept from Java: both start with `admin_kick`, so `//kick_non_gm <name>`
/// also kicks `name` first. An unknown name, or no name, says nothing.
pub(super) fn admin_kick(world: &mut World, client_id: u32, full: &str) {
    let tokens: Vec<&str> = full.split_whitespace().collect();
    if tokens.len() > 1
        && let Some(player) = world_player(world, tokens[1])
    {
        let name = player_name_or_empty(world, player);
        disconnect(world, player);
        send_sys_message(
            world,
            client_id,
            &format!("You kicked {name} from the game."),
        );
    }
    if full.starts_with("admin_kick_non_gm") {
        let targets: Vec<i32> = world_player_oids(world)
            .into_iter()
            .filter(|oid| {
                !world
                    .objects
                    .get_component::<Player>(oid)
                    .is_some_and(|p| p.is_gm(&world.data))
            })
            .collect();
        let counter = targets.len();
        for oid in targets {
            disconnect(world, oid);
        }
        send_sys_message(world, client_id, &format!("Kicked {counter} players."));
    }
}

/// `AdminMenu`'s `//kick_menu <name>`: the kick, its line as a plain
/// message, then the character menu.
pub(super) fn admin_kick_menu(world: &mut World, client_id: u32, full: &str) {
    let tokens: Vec<&str> = full.split_whitespace().collect();
    if tokens.len() > 1 {
        let text = match world_player(world, tokens[1]) {
            Some(player) => {
                let name = player_name_or_empty(world, player);
                disconnect(world, player);
                format!("You kicked {name} from the game.")
            }
            None => format!("Player {} was not found in the game.", tokens[1]),
        };
        send_message(world, client_id, &text);
    }
    super::menu::show_admin_html(world, client_id, "charmanage.htm");
}

/// `AdminDisconnect`'s `//character_disconnect`: the targeted player, never
/// the GM. Without a player target it says nothing.
pub(super) fn admin_character_disconnect(world: &mut World, client_id: u32, object_id: i32) {
    let Some(player) = target::current_player(world, object_id) else {
        return;
    };
    if player == object_id {
        send_sys_message(world, client_id, "You cannot logout your own character.");
        return;
    }
    let name = player_name_or_empty(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("Character {name} disconnected from server."),
    );
    disconnect(world, player);
}

/// `AdminGmChat`'s `//gmchat <text>` and `//gmchat_menu <text>`: an
/// `ALLIANCE` line from no one, under the GM's name, to every GM.
///
/// Kept from Java: the text is the command past its 13th (menu: 18th)
/// character, so a bare `//gmchat` sends nothing and says nothing.
/// `//gmchat_menu` also puts `gm_menu.htm` up, with or without text.
pub(super) fn admin_gmchat(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let menu = full.starts_with("admin_gmchat_menu");
    let offset = if menu { 18 } else { 13 };
    if let Some(text) = full.get(offset..) {
        let name = player_name_or_empty(world, object_id);
        let say = server_packets::creature_say(
            0,
            crate::enums::ChatType::Alliance,
            &name,
            text,
            None,
            None,
        );
        for cs in world.clients.values() {
            if let ClientSession::InGame(s) = cs
                && world
                    .objects
                    .get_component::<Player>(&s.player_object_id())
                    .is_some_and(|p| p.is_gm(&world.data))
            {
                cs.send(say.clone());
            }
        }
    }
    if menu {
        super::menu::show_admin_html(world, client_id, "gm_menu.htm");
    }
}

/// `AdminChangeAccessLevel`'s `//changelvl <level>` (the targeted player) and
/// `//changelvl <name> <level>`.
///
/// Kept from Java:
/// - The command is split on single spaces, so a doubled space is an extra
///   part and the command does nothing.
/// - A bad level in the two-part form is the usage line; in the three-part
///   form it is an exception, logged and nothing said.
/// - An offline character is updated in the database by name, and only the
///   GM's line says whether that matched anyone.
pub(super) fn admin_changelvl(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let parts = java_split(full);
    match parts.len() {
        2 => {
            let Ok(lvl) = parts[1].parse::<i32>() else {
                send_sys_message(
                    world,
                    client_id,
                    "Usage: //changelvl <target_new_level> | <player_name> <new_level>",
                );
                return;
            };
            match target::current_player(world, object_id) {
                Some(player) => online_change(world, client_id, player, lvl),
                None => send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET),
            }
        }
        3 => {
            let name = parts[1];
            let Ok(lvl) = parts[2].parse::<i32>() else {
                tracing::warn!("//changelvl: For input string: \"{}\"", parts[2]);
                return;
            };
            if let Some(player) = world_player(world, name) {
                online_change(world, client_id, player, lvl);
                return;
            }
            match crate::game_loop::mail::char_id_by_name(world, name) {
                Some(char_id) => {
                    let _ = world.db.send(crate::db::DbCommand::SetAccessLevel {
                        char_id,
                        level: lvl,
                    });
                    send_sys_message(
                        world,
                        client_id,
                        &format!("Character's access level is now set to {lvl}"),
                    );
                }
                None => send_sys_message(
                    world,
                    client_id,
                    "Character not found or access level unaltered.",
                ),
            }
        }
        _ => {}
    }
}

/// `AdminChangeAccessLevel.onlineChange`. A negative level bans: the player
/// is told and disconnected.
fn online_change(world: &mut World, client_id: u32, player: i32, lvl: i32) {
    if lvl < 0 {
        set_access(world, player, lvl, false, true);
        if let Some(pcid) = super::helpers::client_for_player(world, player) {
            send_message(world, pcid, "Your character has been banned. Bye.");
        }
        disconnect(world, player);
        return;
    }
    // `AdminData.getAccessLevel(lvl) != null`: a miss is the level-0 fallback.
    let al = world.data.admin.access_level(lvl);
    if al.level != lvl {
        send_sys_message(
            world,
            client_id,
            &format!(
                "You are trying to set unexisting access level: {lvl} please try again with a valid one!"
            ),
        );
        return;
    }
    let (al_name, al_level) = (al.name.clone(), al.level);
    set_access(world, player, lvl, true, true);
    if let Some(pcid) = super::helpers::client_for_player(world, player) {
        send_message(
            world,
            pcid,
            &format!("Your access level has been changed to {al_name} ({al_level})."),
        );
    }
    let name = player_name_or_empty(world, player);
    send_message(
        world,
        client_id,
        &format!("{name}'s access level has been changed to {al_name} ({al_level})."),
    );
}

/// `AdminGm`'s `//gm`: the GM drops to level 0 for this session, without
/// touching the database.
pub(super) fn admin_gm(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full != "admin_gm" || !super::helpers::is_gm(world, object_id) {
        return;
    }
    set_access(world, object_id, 0, true, false);
    send_sys_message(
        world,
        client_id,
        "You deactivated your GM access for this session, if you login again you will be GM again, in order to remove your access completely please shift yourself and set your accesslevel to 0.",
    );
}

/// `Player.setAccessLevel(level, broadcast, updateInDb)`: an undefined level
/// is level 0, and level 0 is `DefaultAccessLevel` when that is set. The
/// colours follow the level; the database gets the level actually set.
fn set_access(world: &mut World, target: i32, level: i32, broadcast: bool, update_in_db: bool) {
    let resolved = world.data.admin.access_level(level).level;
    let level = world
        .data
        .admin
        .effective_access_level(resolved, world.data.default_access_level);
    let (name_color, title_color) = {
        let al = world.data.admin.access_level(level);
        (al.name_color, al.title_color)
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.access_level = level;
        p.name_color = name_color;
        p.title_color = title_color;
    }
    if broadcast {
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    }
    if update_in_db {
        let _ = world.db.send(crate::db::DbCommand::SetAccessLevel {
            char_id: target,
            level,
        });
    }
}

/// `AdminTarget`'s `//target <name>`: the named player is clicked on by the
/// GM, as `player.onAction(gm)` does. The name is the command past its 13th
/// character, spaces and all.
pub(super) fn admin_target(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(name) = full.get(13..) else {
        send_sys_message(world, client_id, "Please specify correct name.");
        return;
    };
    match world_player(world, name) {
        Some(player) => crate::game_loop::combat::target::player_click(
            world, client_id, object_id, player, true,
        ),
        None => send_sys_message(world, client_id, &format!("Player {name} not found")),
    }
}

// --- IP tools (Java `AdminEditChar` find_ip/find_dualbox/tracert) -----------

/// A player's live client IP (`Player.getIPAddress`), or `None` when offline.
fn player_ip(world: &World, object_id: i32) -> Option<String> {
    super::helpers::client_for_player(world, object_id)
        .and_then(|cid| world.clients.get(&cid))
        .map(|cs| cs.addr().ip().to_string())
}

/// Every online player's `(object_id, ip)` (the IP tools' shared scan).
fn online_ips(world: &World) -> Vec<(i32, String)> {
    world
        .clients
        .values()
        .filter_map(|cs| match cs {
            ClientSession::InGame(s) => Some((s.player_object_id(), cs.addr().ip().to_string())),
            _ => None,
        })
        .collect()
}

/// The online characters connected from `ip` (Java `findCharactersPerIp`).
pub(crate) fn characters_from_ip(world: &World, ip: &str) -> Vec<i32> {
    online_ips(world)
        .into_iter()
        .filter(|(_, pip)| pip == ip)
        .map(|(oid, _)| oid)
        .collect()
}

/// IPs with `threshold` or more online characters, most-populous first (Java
/// `findDualbox`).
pub(crate) fn dualbox_ips(world: &World, threshold: usize) -> Vec<(String, usize)> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (_, ip) in online_ips(world) {
        *counts.entry(ip).or_default() += 1;
    }
    let mut hits: Vec<(String, usize)> = counts
        .into_iter()
        .filter(|(_, c)| *c >= threshold)
        .collect();
    hits.sort_by_key(|b| std::cmp::Reverse(b.1));
    hits
}

/// `AdminEditChar`'s `//find_ip <ip>` — list the online characters connected
/// from a given IP.
pub(super) fn admin_find_ip(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(ip) = args.first() else {
        send_sys_message(world, client_id, "Usage: //find_ip <a.b.c.d>");
        return;
    };
    let matches = characters_from_ip(world, ip);
    send_sys_message(world, client_id, &format!("=== Characters from {ip} ==="));
    if matches.is_empty() {
        send_sys_message(world, client_id, "None online.");
        return;
    }
    for oid in matches {
        if let Some(p) = world.objects.get_component::<Player>(&oid) {
            send_sys_message(world, client_id, &format!("{} (Lv {})", p.name, p.level));
        }
    }
}

/// `AdminEditChar`'s `//find_dualbox [n]` — IPs with `n` or more online
/// characters (default 2). Java's default `multibox` is 2.
///
/// The result is the **`dualbox.htm` panel**, not chat lines: Java fills
/// `%multibox%` and `%results%` and sends the page, where each IP is an
/// `admin_find_ip` link and the footer buttons re-run the search at 2/3/4/5.
/// Printing the hits to system chat (what this did) threw away both the links
/// and the buttons (GitHub #6).
///
/// `strict` is the `//strict_find_dualbox` variant. Java groups by a wider key
/// there (`IpPack`, i.e. IP plus the client's hardware hashes); the port has no
/// hardware id, so the two searches find the same thing — but the panel still
/// has to say which one it is, or its footer buttons send the GM back to the
/// other command.
pub(super) fn admin_find_dualbox(world: &mut World, client_id: u32, args: &[&str], strict: bool) {
    let threshold = nth_arg::<usize>(args, 0).filter(|&n| n >= 1).unwrap_or(2);
    let hits = dualbox_ips(world, threshold);
    // Java's row: `<a action="bypass -h admin_find_ip <ip>"><ip> (<count>)</a><br1>`.
    let results: String = hits
        .iter()
        .map(|(ip, count)| {
            format!("<a action=\"bypass -h admin_find_ip {ip}\">{ip} ({count})</a><br1>")
        })
        .collect();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "dualbox.htm",
        &[
            ("multibox", threshold.to_string()),
            ("results", results),
            // `%strict%` picks which command the footer buttons re-run.
            (
                "strict",
                if strict {
                    "strict_".to_string()
                } else {
                    String::new()
                },
            ),
        ],
    );
}

/// `AdminEditChar`'s `//tracert <name>` — show a player's connecting IP (Java
/// dumps the client's route trace; the port has only the peer address, so it
/// reports that — a documented simplification).
pub(super) fn admin_tracert(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    };
    let Some(target) = target else {
        send_sys_message(world, client_id, "Usage: //tracert <player name>");
        return;
    };
    let name = player_name_or_empty(world, target);
    // An offline player's session reaches no one: detached, or none for one
    // restored at boot.
    let offline_play = crate::game_loop::automation::offline_play::offline_play(world, target);
    match player_ip(world, target).filter(|_| offline_play.is_none()) {
        Some(ip) => send_sys_message(world, client_id, &format!("{name} — IP {ip}")),
        None if offline_play == Some(crate::model::OfflinePlay::Detached) => {
            send_sys_message(world, client_id, "Client is detached.")
        }
        None => send_sys_message(world, client_id, "Client is null."),
    }
}

/// `AdminGmChat`'s `//snoop [name]`: the player's chat is mirrored to the GM
/// until either leaves.
///
/// Kept from Java: the name is the command past its 12th character, an
/// unknown name falls back to the GM's target, the GM may snoop themselves,
/// and nothing is said on success.
pub(super) fn admin_snoop(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let named = full
        .get(12..)
        .filter(|n| !n.is_empty())
        .and_then(|n| world_player(world, n));
    let Some(target) = named.or_else(|| target::current(world, object_id)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::SELECT_TARGET);
        return;
    };
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    if let Some(t) = world.objects.get_component_mut::<Player>(&target)
        && !t.snoop_listeners.contains(&object_id)
    {
        t.snoop_listeners.push(object_id);
    }
    if let Some(gm) = world.objects.get_component_mut::<Player>(&object_id)
        && !gm.snooped.contains(&target)
    {
        gm.snooped.push(target);
    }
}

/// `AdminHwid`'s `//hwid` and `//hwinfo`: `charhwinfo.htm` for the targeted
/// player's client hardware. Without a player target, a client or its
/// hardware report, nothing happens.
pub(super) fn admin_hwid(world: &mut World, client_id: u32, object_id: i32) {
    let Some(player) = target::current_player(world, object_id) else {
        return;
    };
    let Some(hw) =
        super::helpers::client_for_player(world, player).and_then(|cid| world.hwids.get(&cid))
    else {
        return;
    };
    let replacements = [
        ("name", player_name_or_empty(world, player)),
        ("macAddress", hw.mac_address.clone()),
        ("windowsPlatformId", hw.windows_platform_id.to_string()),
        ("windowsMajorVersion", hw.windows_major_version.to_string()),
        ("windowsMinorVersion", hw.windows_minor_version.to_string()),
        ("windowsBuildNumber", hw.windows_build_number.to_string()),
        ("cpuName", hw.cpu_name.clone()),
        ("cpuSpeed", hw.cpu_speed.to_string()),
        ("cpuCoreCount", hw.cpu_core_count.to_string()),
        ("vgaName", hw.vga_name.clone()),
        ("vgaDriverVersion", hw.vga_driver_version.clone()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "charhwinfo.htm", &replacements);
}

/// `AdminRepairChar`'s `//repair <name>` and `//restore <name>`: the
/// character is moved to Giran in the database, its shortcuts deleted and
/// every item of it put back in the inventory.
///
/// Kept from Java: nothing is said either way, an online character is
/// repaired too (its next save writes over the position), and every item,
/// warehouse ones included, goes to the inventory.
pub(super) fn admin_repair_char(world: &mut World, full: &str) {
    let parts = java_split(full);
    if parts.len() != 2 {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::RepairCharacter {
        char_name: parts[1].to_string(),
    });
}

/// `AdminServerInfo`'s `//serverinfo`: `serverinfo.htm`.
///
/// The JVM figures have process ones in their place: the memory lines are
/// the process's resident memory against the machine's, the thread lines
/// all read the process's thread count with no daemon threads, and the
/// collector lines read `None`, `0` and `0`. The clock is UTC, as
/// everywhere in the port, and the uptime counts from the game loop's
/// first tick.
pub(super) fn admin_serverinfo(world: &World, client_id: u32, full: &str) {
    if full != "admin_serverinfo" {
        return;
    }
    let mb = 0x10_0000;
    let used = crate::game_loop::upkeep::shutdown::process_memory_bytes();
    let total = machine_memory_bytes();
    let threads = process_thread_count();
    let minutes = crate::game_loop::upkeep::game_time::game_time_minutes();
    let now = commons::util::now_millis();
    let (_, _, _, hour, minute, _) = commons::util::civil_from_millis(now);
    let up_minutes = world.tick * crate::game_loop::TICK.as_millis() as u64 / 60_000;
    let all = world_player_oids(world);
    let detached = |oid: &i32| {
        crate::game_loop::commerce::offline_trade::is_offline_trader(world, *oid)
            || crate::game_loop::automation::offline_play::offline_play(world, *oid).is_some()
    };
    let gms = all
        .iter()
        .filter(|oid| !detached(oid) && super::helpers::is_gm(world, **oid))
        .count();
    let real: std::collections::HashSet<String> = all
        .iter()
        .filter(|oid| !detached(oid))
        .filter_map(|oid| player_ip(world, *oid))
        .collect();
    let replacements = [
        ("os_name", os_name().to_string()),
        ("os_ver", os_version()),
        (
            "slots",
            format!("{}/{}", all.len(), world.cfg.server.maximum_online_users),
        ),
        ("gameTime", format!("{}:{}", minutes / 60, minutes % 60)),
        (
            "dayNight",
            if crate::game_loop::upkeep::game_time::is_night_at(now) {
                "Night"
            } else {
                "Day"
            }
            .to_string(),
        ),
        (
            "geodata",
            if world.path_finding > 0 {
                "Enabled"
            } else {
                "Disabled"
            }
            .to_string(),
        ),
        (
            "serverTime",
            format!(
                "{:02}:{minute:02} {}",
                if hour % 12 == 0 { 12 } else { hour % 12 },
                if hour < 12 { "AM" } else { "PM" }
            ),
        ),
        (
            "serverUpTime",
            format!(
                "{} Days, {} Hours, {} Minutes",
                up_minutes / 1440,
                up_minutes % 1440 / 60,
                up_minutes % 60
            ),
        ),
        ("onlineAll", all.len().to_string()),
        (
            "offlineTrade",
            all.iter().filter(|oid| detached(oid)).count().to_string(),
        ),
        ("onlineGM", gms.to_string()),
        ("onlineReal", real.len().to_string()),
        ("usedMem", format!("{} Mb", used / mb)),
        ("freeMem", format!("{} Mb", total.saturating_sub(used) / mb)),
        ("totalMem", format!("{} Mb", total / mb)),
        ("live", threads.to_string()),
        ("nondaemon", threads.to_string()),
        ("daemon", "0".to_string()),
        ("peak", threads.to_string()),
        ("totalstarted", threads.to_string()),
        ("gcol", "None".to_string()),
        ("colcount", "0".to_string()),
        ("coltime", "0".to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "serverinfo.htm", &replacements);
}

/// Java's `os.name`.
fn os_name() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "Mac OS X",
        "windows" => "Windows",
        other => other,
    }
}

/// Java's `os.version`: the kernel release on Linux.
fn os_version() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// The machine's memory, from `/proc/meminfo`.
fn machine_memory_bytes() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()
        })
        .map_or(0, |kb| kb * 1024)
}

/// The process's thread count, from `/proc/self/status`.
fn process_thread_count() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Threads:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// `AdminPunishment`
// ---------------------------------------------------------------------------

const PUNISHMENT_TYPES: [PunishmentType; 4] = [
    PunishmentType::Ban,
    PunishmentType::ChatBan,
    PunishmentType::PartyBan,
    PunishmentType::Jail,
];
const PUNISHMENT_AFFECTS: [PunishmentAffect; 4] = [
    PunishmentAffect::Account,
    PunishmentAffect::Character,
    PunishmentAffect::Ip,
    PunishmentAffect::Hwid,
];

fn implode_types() -> String {
    PUNISHMENT_TYPES.map(|t| t.as_str()).join(";")
}

fn implode_affects() -> String {
    PUNISHMENT_AFFECTS.map(|a| a.as_str()).join(";")
}

/// `AdminPunishment.findCharId`: a character name becomes its id, anything
/// else stays as it is.
fn find_char_id(world: &World, key: &str) -> String {
    crate::game_loop::mail::char_id_by_name(world, key)
        .filter(|id| *id > 0)
        .map_or_else(|| key.to_string(), |id| id.to_string())
}

/// The CHARACTER affect's name check: `S1_DOES_NOT_EXIST` for a name no
/// character has.
fn char_name_exists(world: &World, client_id: u32, name: &str) -> bool {
    if crate::game_loop::mail::char_id_by_name(world, name).is_some() {
        return true;
    }
    send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_DOES_NOT_EXIST,
        &[server_packets::SmParam::Text(name.to_string())],
    );
    false
}

/// `dd/MM/yyyy HH:mm:ss`, UTC as everywhere in the port.
fn format_expiration(expiration: i64) -> String {
    let (year, month, day, hour, minute, second) = commons::util::civil_from_millis(expiration);
    format!("{day:02}/{month:02}/{year:04} {hour:02}:{minute:02}:{second:02}")
}

/// Java `GMAudit.logAction(gm, action, target, params)`, written whatever
/// `GMAudit` says.
fn log_action(world: &World, gm: i32, action: &str, target: &str, params: &str) {
    audit::record(
        audit::Category::GmAudit,
        json!({
            "gm": format!("{} [{gm}]", player_name_or_empty(world, gm)),
            "action": action,
            "target": target,
            "params": params,
        }),
    );
}

/// `AdminPunishment`: `//punishment [info <key> <affect> | player [name]]`,
/// `//punishment_add <key> <affect> <type> <minutes> <reason>`,
/// `//punishment_remove <key> <affect> <type>`, and the shortcuts
/// `//ban_char`, `//ban_acc`, `//ban_hwid`, `//ban_chat`, `//jail` and their
/// `un` forms, each `<key>` only.
///
/// Kept from Java:
/// - The shortcuts are permanent, with Java's reasons; any token past the
///   key is ignored, and without a key they do nothing.
/// - A CHARACTER key is a name, swapped for the character's id; the pages
///   and lines show the name.
/// - The expiration is digits or `-1`; above zero it is minutes from now,
///   otherwise it is stored as given, and either `0` or `-1` never ends.
/// - An IP key is refused for a loopback address or one of the game
///   server's own; a key that is no address is looked up as a host name.
/// - `$` in the reason is escaped, `\r\n` becomes `<br1>` and the angle
///   brackets are entities.
/// - A successful add or remove puts the key's info page back up.
/// - An unknown `//punishment` subcommand does nothing.
pub(super) fn admin_punishment(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let tokens: Vec<&str> = command.split_whitespace().collect();
    let Some((&cmd, rest)) = tokens.split_first() else {
        return;
    };
    let arg = |i: usize| rest.get(i).map(|s| s.to_string());
    match cmd {
        "admin_punishment" => match rest.first().copied() {
            None => super::menu::show_admin_html_replace(
                world,
                client_id,
                "punishments/punishment.htm",
                &[
                    ("punishments", implode_types()),
                    ("affects", implode_affects()),
                ],
            ),
            Some("info") => punishment_info(world, client_id, arg(1), arg(2)),
            Some("player") => {
                let named = rest.get(1).and_then(|n| world_player(world, n));
                let Some(target) = named.or_else(|| target::current_player(world, object_id))
                else {
                    send_sys_message(world, client_id, "You must target player!");
                    return;
                };
                let (name, account) = world
                    .objects
                    .get_component::<Player>(&target)
                    .map(|p| (p.name.clone(), p.account.clone()))
                    .unwrap_or_default();
                let ip = player_ip(world, target).unwrap_or_default();
                let hwid = super::helpers::client_for_player(world, target)
                    .and_then(|cid| world.hwids.get(&cid))
                    .map_or_else(|| "Unknown".to_string(), |h| h.mac_address.clone());
                super::menu::show_admin_html_replace(
                    world,
                    client_id,
                    "punishments/punishment-player.htm",
                    &[
                        ("player_name", name.clone()),
                        ("punishments", implode_types()),
                        ("acc", account),
                        ("char", name),
                        ("ip", ip),
                        ("hwid", hwid),
                    ],
                );
            }
            Some(_) => {}
        },
        "admin_punishment_add" => {
            let reason = (rest.len() > 4).then(|| {
                rest[4..]
                    .join(" ")
                    .replace('$', "\\$")
                    .replace("\r\n", "<br1>")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            });
            punishment_add(
                world,
                client_id,
                object_id,
                cmd,
                [arg(0), arg(1), arg(2), arg(3), reason],
            );
        }
        "admin_punishment_remove" => {
            punishment_remove(world, client_id, object_id, cmd, [arg(0), arg(1), arg(2)]);
        }
        _ => {
            let Some((add, affect, ptype, reason)) = punishment_shortcut(cmd) else {
                return;
            };
            let Some(key) = rest.first() else {
                return;
            };
            let line = if add {
                format!(
                    "admin_punishment_add {key} {} {} 0 {reason}",
                    affect.as_str(),
                    ptype.as_str()
                )
            } else {
                format!(
                    "admin_punishment_remove {key} {} {}",
                    affect.as_str(),
                    ptype.as_str()
                )
            };
            admin_punishment(world, client_id, object_id, &line);
        }
    }
}

/// The shortcut commands: add or remove, the affect, the type and the
/// reason.
fn punishment_shortcut(
    cmd: &str,
) -> Option<(bool, PunishmentAffect, PunishmentType, &'static str)> {
    use PunishmentAffect as A;
    use PunishmentType as T;
    Some(match cmd {
        "admin_ban_char" => (true, A::Character, T::Ban, "Banned by admin"),
        "admin_unban_char" => (false, A::Character, T::Ban, ""),
        "admin_ban_acc" => (true, A::Account, T::Ban, "Banned by admin"),
        "admin_unban_acc" => (false, A::Account, T::Ban, ""),
        "admin_ban_hwid" => (true, A::Hwid, T::Ban, "Banned by admin"),
        "admin_unban_hwid" => (false, A::Hwid, T::Ban, ""),
        "admin_ban_chat" => (true, A::Character, T::ChatBan, "Chat banned by admin"),
        "admin_unban_chat" => (false, A::Character, T::ChatBan, ""),
        "admin_jail" => (true, A::Character, T::Jail, "Jailed by admin"),
        "admin_unjail" => (false, A::Character, T::Jail, ""),
        _ => return None,
    })
}

/// `//punishment info <key> <affect>`: `punishment-info.htm`, one row per
/// type the key has.
fn punishment_info(world: &mut World, client_id: u32, key: Option<String>, af: Option<String>) {
    let (Some(name), Some(af)) = (key, af) else {
        send_sys_message(world, client_id, "Not enough data specified!");
        return;
    };
    let Some(affect) = PunishmentAffect::from_name(&af) else {
        send_sys_message(
            world,
            client_id,
            "Incorrect value specified for affect type!",
        );
        return;
    };
    let mut key = name.clone();
    if affect == PunishmentAffect::Character {
        if !char_name_exists(world, client_id, &name) {
            return;
        }
        key = find_char_id(world, &key);
    }
    let mut rows = String::new();
    for ptype in PUNISHMENT_TYPES {
        if let Some(p) = world.punishments.get(&key, affect, ptype) {
            let expire = if p.expiration > 0 {
                format_expiration(p.expiration)
            } else {
                "never".to_string()
            };
            rows.push_str(&format!(
                "<tr><td><font color=\"LEVEL\">{t}</font></td><td>{expire}</td><td><a action=\"bypass -h admin_punishment_remove {name} {a} {t}\">Remove</a></td></tr>",
                t = ptype.as_str(),
                a = affect.as_str(),
            ));
        }
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "punishments/punishment-info.htm",
        &[
            ("player_name", name),
            ("punishments", rows),
            ("affects", implode_affects()),
            ("affect_type", affect.as_str().to_string()),
        ],
    );
}

/// `admin_punishment_add`: key, affect, type, expiration and reason.
fn punishment_add(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cmd: &str,
    fields: [Option<String>; 5],
) {
    let [Some(name), Some(af), Some(t), Some(exp), Some(reason)] = fields else {
        send_sys_message(world, client_id, "Please fill all the fields!");
        return;
    };
    let numeric = !exp.is_empty() && exp.chars().all(|c| c.is_ascii_digit());
    if !numeric && exp != "-1" {
        send_sys_message(
            world,
            client_id,
            "Incorrect value specified for expiration time!",
        );
        return;
    }
    // `Integer.parseInt`: past `i32` it throws, and the command stops there.
    let Ok(minutes) = exp.parse::<i32>() else {
        tracing::warn!("//punishment_add: For input string: \"{exp}\"");
        return;
    };
    let expiration = if minutes > 0 {
        commons::util::now_millis() + i64::from(minutes) * 60 * 1000
    } else {
        i64::from(minutes)
    };
    let (Some(affect), Some(ptype)) = (
        PunishmentAffect::from_name(&af),
        PunishmentType::from_name(&t),
    ) else {
        send_sys_message(
            world,
            client_id,
            "Incorrect value specified for affect/punishment type!",
        );
        return;
    };
    let mut key = name.clone();
    match affect {
        PunishmentAffect::Character => {
            if !char_name_exists(world, client_id, &name) {
                return;
            }
            key = find_char_id(world, &key);
        }
        PunishmentAffect::Ip => {
            if let Err(e) = check_ban_address(world, &key) {
                send_sys_message(world, client_id, "You've entered an incorrect IP address!");
                send_message(world, client_id, &e);
                return;
            }
        }
        _ => {}
    }
    if world.punishments.has_punishment(&key, affect, ptype) {
        send_sys_message(
            world,
            client_id,
            "Target is already affected by that punishment.",
        );
        return;
    }
    let by = player_name_or_empty(world, object_id);
    super::super::moderation::punishment::start_punishment(
        world, key, affect, ptype, expiration, reason, by,
    );
    send_sys_message(
        world,
        client_id,
        &format!(
            "Punishment {} have been applied to: {} {name}!",
            ptype.as_str(),
            affect.as_str()
        ),
    );
    log_action(world, object_id, cmd, affect.as_str(), &name);
    punishment_info(
        world,
        client_id,
        Some(name),
        Some(affect.as_str().to_string()),
    );
}

/// The IP affect's `InetAddress.getByName` check, with Java's exception
/// messages.
fn check_ban_address(world: &World, key: &str) -> Result<(), String> {
    use std::net::ToSocketAddrs;
    let addr = match key.parse::<std::net::IpAddr>() {
        Ok(ip) => ip,
        Err(_) => (key, 0)
            .to_socket_addrs()
            .map_err(|e| format!("{key}: {e}"))?
            .next()
            .map(|a| a.ip())
            .ok_or_else(|| format!("{key}: Name or service not known"))?,
    };
    if addr.is_loopback() {
        return Err("You cannot ban any local address!".to_string());
    }
    if world.cfg.game_server_hosts.contains(&addr.to_string()) {
        return Err("You cannot ban your gameserver's address!".to_string());
    }
    Ok(())
}

/// `admin_punishment_remove`: key, affect and type.
fn punishment_remove(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cmd: &str,
    fields: [Option<String>; 3],
) {
    let [Some(name), Some(af), Some(t)] = fields else {
        send_sys_message(world, client_id, "Not enough data specified!");
        return;
    };
    let (Some(affect), Some(ptype)) = (
        PunishmentAffect::from_name(&af),
        PunishmentType::from_name(&t),
    ) else {
        send_sys_message(
            world,
            client_id,
            "Incorrect value specified for affect/punishment type!",
        );
        return;
    };
    let mut key = name.clone();
    if affect == PunishmentAffect::Character {
        if !char_name_exists(world, client_id, &name) {
            return;
        }
        key = find_char_id(world, &key);
    }
    if !world.punishments.has_punishment(&key, affect, ptype) {
        send_sys_message(
            world,
            client_id,
            "Target is not affected by that punishment!",
        );
        return;
    }
    super::super::moderation::punishment::stop_punishment(world, &key, affect, ptype);
    send_sys_message(
        world,
        client_id,
        &format!(
            "Punishment {} have been stopped to: {} {name}!",
            ptype.as_str(),
            affect.as_str()
        ),
    );
    log_action(world, object_id, cmd, affect.as_str(), &name);
    punishment_info(
        world,
        client_id,
        Some(name),
        Some(affect.as_str().to_string()),
    );
}

/// `AdminMenu`'s `//ban_menu <name>` and `//unban_menu <name>`: the rest of
/// the command goes to `//ban_char` (`//unban_char`) through the command
/// handler, confirmation and all, then the character menu goes up.
pub(super) fn admin_ban_menu(world: &mut World, client_id: u32, full: &str, unban: bool) {
    let (sub, offset) = if unban {
        ("admin_unban_char", 16)
    } else {
        ("admin_ban_char", 14)
    };
    if full.split_whitespace().count() > 1
        && let Some(rest) = full.get(offset..)
    {
        super::use_admin_command(world, client_id, &format!("{sub}{rest}"), true);
    }
    super::menu::show_admin_html(world, client_id, "charmanage.htm");
}
