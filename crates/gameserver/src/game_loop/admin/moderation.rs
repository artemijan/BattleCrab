//! Moderation & session commands — disconnects (`//kick`,
//! `//character_disconnect`), GM chat and snooping (`AdminGmChat`), access-level
//! management (`//changelvl`, `//gm`), targeting (`//target`), the punishment
//! console (`AdminPunishment`), the IP tools of `AdminEditChar`, `//hwid`,
//! `//repair` and `//serverinfo`.
//!
//! Round 18 compared every command here against Java line by line; the replies
//! are Java's own strings (`sendSysMessage`, which is a plain `sendMessage`
//! with this dist's `GMStartupBuilderHide = False`).

use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{disconnect_player, send_sm_bare_to_client};
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets::{self, sm_ids};

use super::{lookup::find_online_player, send_message};

/// Java `command.substring(n)`: `None` where Java throws
/// `StringIndexOutOfBoundsException` (the command is shorter than `n`).
fn tail(full: &str, n: usize) -> Option<&str> {
    full.get(n..)
}

/// `AdminKick`'s `//kick <name>` — the named online player only (Java reads no
/// target), logged out cleanly (`Disconnection.of(...).storeAndDeleteWith`).
/// No name or an unknown one does nothing at all, as in Java.
pub(super) fn admin_kick(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(name) = args.first() else {
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        return;
    };
    let target_name = player_name_or_empty(world, target);
    disconnect_player(world, target);
    send_message(
        world,
        client_id,
        &format!("You kicked {target_name} from the game."),
    );
}

/// `AdminKick`'s `//kick_non_gm` — log out every non-GM player in
/// `World.getPlayers()`, offline shops included (`storeMe` + `deleteMe`; the
/// shop's rows stay, as Java leaves `OfflineTraderTable` alone here).
pub(super) fn admin_kick_non_gm(world: &mut World, client_id: u32) {
    let targets: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .filter(|oid| {
            !world
                .objects
                .get_component::<Player>(oid)
                .is_some_and(|p| p.is_gm(&world.data))
        })
        .collect();
    let n = targets.len();
    for oid in targets {
        if world.offline_traders.remove(&oid).is_some() {
            crate::game_loop::net::store_and_remove_player(world, oid);
        } else {
            disconnect_player(world, oid);
        }
    }
    send_message(world, client_id, &format!("Kicked {n} players."));
}

/// `AdminDisconnect`'s `//character_disconnect` — log out the targeted player.
/// A missing or non-player target is a silent no-op (Java returns).
pub(super) fn admin_character_disconnect(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    if target == object_id {
        send_message(world, client_id, "You cannot logout your own character.");
        return;
    }
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("Character {name} disconnected from server."),
    );
    disconnect_player(world, target);
}

/// `AdminGmChat`'s `//gmchat <text>` / `//gmchat_menu <text>` — the text is
/// everything after the command word, spaces kept (`command.substring(13)` /
/// `substring(18)`), sent to every GM, hidden ones included
/// (`AdminData.broadcastToGMs`, `ChatType.ALLIANCE`, null speaker). A bare
/// command is Java's caught `StringIndexOutOfBoundsException`: nothing.
pub(super) fn admin_gmchat(world: &mut World, object_id: i32, full: &str, menu: bool) {
    let Some(text) = tail(full, if menu { 18 } else { 13 }) else {
        return;
    };
    let name = player_name_or_empty(world, object_id);
    let say = server_packets::creature_say(0, data::enums::ChatType::Alliance, &name, text, None);
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs
            && world
                .objects
                .get_component::<Player>(&s.player_object_id())
                .is_some_and(|p| p.is_gm(&world.data))
        {
            cs.send(say.clone());
            crate::game_loop::social::chat::snoop::mirror_say(world, s.player_object_id(), &say);
        }
    }
}

/// `AdminChangeAccessLevel`'s `//changelvl <level>` (the targeted player) or
/// `//changelvl <name> <level>` (online, else the `characters` row by name).
pub(super) fn admin_changelvl(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    match args {
        [level] => {
            let Ok(level) = level.parse::<i32>() else {
                send_message(
                    world,
                    client_id,
                    "Usage: //changelvl <target_new_level> | <player_name> <new_level>",
                );
                return;
            };
            let Some(target) = target::current_player(world, object_id) else {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            };
            online_change(world, client_id, target, level);
        }
        [name, level] => {
            // Java's `Integer.parseInt(parts[2])` is outside any try here: a
            // bad number throws out of the handler and the GM hears nothing.
            let Ok(level) = level.parse::<i32>() else {
                return;
            };
            if let Some(target) = find_online_player(world, name) {
                online_change(world, client_id, target, level);
                return;
            }
            // `UPDATE characters SET accesslevel=? WHERE char_name=?` — the
            // update count decides the reply. The boot-time name table is
            // Java's `CharInfoTable` and finds the same row.
            match crate::game_loop::mail::char_id_by_name(world, name) {
                Some(char_id) => {
                    record_character_level(world, client_id, char_id, level);
                    let _ = world
                        .db
                        .send(db::DbCommand::SetAccessLevel { char_id, level });
                    world.char_access_levels.insert(char_id, level);
                    send_message(
                        world,
                        client_id,
                        &format!("Character's access level is now set to {level}"),
                    );
                }
                None => send_message(
                    world,
                    client_id,
                    "Character not found or access level unaltered.",
                ),
            }
        }
        // Java acts only on two or three parts; anything else is silent.
        _ => {}
    }
}

/// The audit record of a character's new access level, whatever `GMAudit` says.
fn record_character_level(world: &World, client_id: u32, target: i32, level: i32) {
    let name = crate::game_loop::mail::char_name_by_id(world, target);
    let by = client_name(world, client_id);
    engine::record_access_level(PunishmentAffect::Character, &name, level, &by);
}

/// `AdminChangeAccessLevel.onlineChange`.
fn online_change(world: &mut World, client_id: u32, target: i32, level: i32) {
    if level < 0 {
        record_character_level(world, client_id, target, level);
        set_access(world, target, level, false, true);
        if let Some(cid) = super::helpers::client_for_player(world, target) {
            send_message(world, cid, "Your character has been banned. Bye.");
        }
        disconnect_player(world, target);
        return;
    }
    // Java `AdminData.getAccessLevel(lvl) != null` — the tier must exist.
    let al = world.data.admin.access_level(level);
    if al.level != level {
        send_message(
            world,
            client_id,
            &format!(
                "You are trying to set unexisting access level: {level} please try again with a valid one!"
            ),
        );
        return;
    }
    let label = format!("{} ({})", al.name, al.level);
    record_character_level(world, client_id, target, level);
    set_access(world, target, level, true, true);
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        send_message(
            world,
            cid,
            &format!("Your access level has been changed to {label}."),
        );
    }
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("{name}'s access level has been changed to {label}."),
    );
}

/// `AdminGm`'s `//gm` — drop the caller's own GM access for this session
/// (`deleteGm` + `setAccessLevel(0, broadcast=true, updateInDb=false)`).
pub(super) fn admin_gm(world: &mut World, client_id: u32, object_id: i32) {
    set_access(world, object_id, 0, true, false);
    send_message(
        world,
        client_id,
        "You deactivated your GM access for this session, if you login again you will be GM again, in order to remove your access completely please shift yourself and set your accesslevel to 0.",
    );
}

/// Java `Player.setAccessLevel(level, broadcast, updateInDb)`: resolve the tier
/// (an undefined one is "User", a 0 is promoted to `DefaultAccessLevel`), take
/// its name/title colours, optionally rebroadcast and persist the *resolved*
/// level, and keep `CharInfoTable` in step.
fn set_access(world: &mut World, target: i32, level: i32, broadcast: bool, persist: bool) {
    let resolved = {
        let admin = &world.data.admin;
        let level = admin.access_level(level).level;
        admin.effective_access_level(level, world.data.default_access_level)
    };
    let (name_color, title_color) = {
        let al = world.data.admin.access_level(resolved);
        (al.name_color, al.title_color)
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.access_level = resolved;
        p.name_color = name_color;
        p.title_color = title_color;
    }
    world.char_access_levels.insert(target, resolved);
    if persist {
        let _ = world.db.send(db::DbCommand::SetAccessLevel {
            char_id: target,
            level: resolved,
        });
    }
    if broadcast {
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    }
}

/// `AdminTarget`'s `//target <name>` — `command.substring(13)`, so the name is
/// the rest of the line. A found player is selected through the ordinary
/// targeting flow (Java `player.onAction(activeChar)`).
pub(super) fn admin_target(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(name) = tail(full, 13) else {
        send_message(world, client_id, "Please specify correct name.");
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_message(world, client_id, &format!("Player {name} not found"));
        return;
    };
    super::target::set_target(world, client_id, object_id, Some(target));
}

/// `AdminGmChat.snoop`: `//snoop <name>` (`command.substring(12)`), falling
/// back to the GM's target. Java replies only on failure.
pub(super) fn admin_snoop(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let named = if full.len() > 12 {
        tail(full, 12).and_then(|name| find_online_player(world, name))
    } else {
        None
    };
    let target = match named {
        Some(t) => t,
        None => {
            let Some(t) = target::current(world, object_id) else {
                send_sm_bare_to_client(world, client_id, sm_ids::SELECT_TARGET);
                return;
            };
            if !world.objects.has_component::<Player>(&t) {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            }
            t
        }
    };
    // `player.addSnooper(gm)` + `gm.addSnooped(player)`, both deduplicated.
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

// --- Punishment console (Java `AdminPunishment`) -----------------------------

use crate::game_loop::combat::target;
use crate::game_loop::moderation::punishment as engine;
use data::model::punishment::{PunishmentAffect, PunishmentType};

/// `PunishmentType.values()` / `PunishmentAffect.values()` in declaration
/// order — the console's combo boxes and the info page's row order.
const TYPES: [PunishmentType; 4] = [
    PunishmentType::Ban,
    PunishmentType::ChatBan,
    PunishmentType::PartyBan,
    PunishmentType::Jail,
];
const AFFECTS: [PunishmentAffect; 4] = [
    PunishmentAffect::Account,
    PunishmentAffect::Character,
    PunishmentAffect::Ip,
    PunishmentAffect::Hwid,
];

fn implode_types() -> String {
    TYPES.map(|t| t.as_str()).join(";")
}

fn implode_affects() -> String {
    AFFECTS.map(|a| a.as_str()).join(";")
}

/// The GM's display name for the `punishedBy` field.
fn gm_name(world: &World, object_id: i32) -> String {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "System".to_string())
}

/// [`gm_name`] of the player on `client_id`.
fn client_name(world: &World, client_id: u32) -> String {
    gm_name(world, world.player_oid(client_id).unwrap_or(0))
}

/// Java `new StringTokenizer(command, " ")`: the delimiter is the space alone,
/// so a tab or line break stays inside its token.
fn space_tokens(full: &str) -> Vec<&str> {
    full.split(' ').filter(|t| !t.is_empty()).collect()
}

/// The CHARACTER-affect check every console path runs: the name must exist
/// (`CharInfoTable.doesCharNameExist`, offline characters included), and the
/// key becomes the character id (`findCharId`). `None` after telling the GM
/// `S1_DOES_NOT_EXIST`.
fn character_key(world: &World, client_id: u32, name: &str) -> Option<String> {
    let id = find_online_player(world, name)
        .or_else(|| crate::game_loop::mail::char_id_by_name(world, name));
    if id.is_none() {
        super::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_DOES_NOT_EXIST,
            &[server_packets::SmParam::Text(name.to_string())],
        );
    }
    id.map(|id| id.to_string())
}

/// `dd/MM/yyyy HH:mm:ss` — the info page's expiry column.
fn format_expiration(expiration: i64) -> String {
    let (year, month, day, hour, minute, second) = commons::util::civil_from_millis(expiration);
    format!("{day:02}/{month:02}/{year:04} {hour:02}:{minute:02}:{second:02}")
}

/// `//punishment`, `//punishment info <key> <affect>`, `//punishment player
/// [name]`.
pub(super) fn admin_punishment(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let tokens = space_tokens(full);
    match tokens.get(1).copied() {
        None => super::menu::show_admin_html_replace(
            world,
            client_id,
            "punishments/punishment.htm",
            &[
                ("punishments", implode_types()),
                ("affects", implode_affects()),
            ],
        ),
        Some("info") => punishment_info(
            world,
            client_id,
            tokens.get(2).copied(),
            tokens.get(3).copied(),
        ),
        Some("player") => {
            let named = tokens
                .get(2)
                .and_then(|name| find_online_player(world, name));
            let Some(target) = named.or_else(|| target::current_player(world, object_id)) else {
                send_message(world, client_id, "You must target player!");
                return;
            };
            let (name, account) = world
                .objects
                .get_component::<Player>(&target)
                .map(|p| (p.name.clone(), p.account.clone()))
                .unwrap_or_default();
            let ip = player_ip(world, target).unwrap_or_else(|| "null".to_string());
            let hwid = super::helpers::client_for_player(world, target)
                .and_then(|cid| world.hwids.get(&cid))
                .map(|h| h.mac_address.clone())
                .unwrap_or_else(|| "Unknown".to_string());
            super::menu::show_admin_html_replace(
                world,
                client_id,
                "punishments/punishment-player.htm",
                &[
                    ("player_name", name.clone()),
                    ("punishments", implode_types()),
                    ("acc", super::helpers::html_text(&account)),
                    ("char", name),
                    ("ip", ip),
                    ("hwid", super::helpers::html_text(&hwid)),
                ],
            );
        }
        // Java's inner switch has no default: an unknown word does nothing.
        Some(_) => {}
    }
}

/// `//punishment info <key> <affect>` — the punishments one key carries.
fn punishment_info(world: &mut World, client_id: u32, key: Option<&str>, af: Option<&str>) {
    let (Some(name), Some(af)) = (key, af) else {
        send_message(world, client_id, "Not enough data specified!");
        return;
    };
    let Some(affect) = PunishmentAffect::from_name(af) else {
        send_message(
            world,
            client_id,
            "Incorrect value specified for affect type!",
        );
        return;
    };
    let key = if affect == PunishmentAffect::Character {
        let Some(key) = character_key(world, client_id, name) else {
            return;
        };
        key
    } else {
        name.to_string()
    };
    // The key can be a client's hardware id.
    let name = super::helpers::html_text(name);
    let mut rows = String::new();
    for ptype in TYPES {
        if let Some(p) = world.punishments.get(&key, affect, ptype) {
            let expire = if p.expiration > 0 {
                format_expiration(p.expiration)
            } else {
                "never".to_string()
            };
            let t = ptype.as_str();
            rows.push_str(&format!(
                "<tr><td><font color=\"LEVEL\">{t}</font></td><td>{expire}</td><td><a action=\"bypass -h admin_punishment_remove {name} {} {t}\">Remove</a></td></tr>",
                affect.as_str()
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

/// `//punishment_add <key> <affect> <type> <minutes> <reason…>`. Java's
/// `GMAudit.logAction` at the end is the engine's own audit record here.
pub(super) fn admin_punishment_add(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let tokens = space_tokens(full);
    let (Some(&name), Some(&af), Some(&ty), Some(&exp)) =
        (tokens.get(1), tokens.get(2), tokens.get(3), tokens.get(4))
    else {
        send_message(world, client_id, "Please fill all the fields!");
        return;
    };
    if tokens.len() < 6 {
        send_message(world, client_id, "Please fill all the fields!");
        return;
    }
    // Java also escapes every `$` here (`\$`), a guard for its regex-based
    // html replace — which escapes it again and then throws "Illegal group
    // reference" on the stray backslash. J, fixed: the port's replace is
    // literal, so the reason keeps its `$` as typed.
    let reason = tokens[5..]
        .join(" ")
        .replace("\r\n", "<br1>")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let numeric = !exp.is_empty() && exp.bytes().all(|b| b.is_ascii_digit());
    if !numeric && exp != "-1" {
        send_message(
            world,
            client_id,
            "Incorrect value specified for expiration time!",
        );
        return;
    }
    let Ok(minutes) = exp.parse::<i32>() else {
        return; // Java's `Integer.parseInt` overflow escapes the handler.
    };
    let (Some(affect), Some(ptype)) = (
        PunishmentAffect::from_name(af),
        PunishmentType::from_name(ty),
    ) else {
        send_message(
            world,
            client_id,
            "Incorrect value specified for affect/punishment type!",
        );
        return;
    };
    let key = match affect {
        PunishmentAffect::Character => {
            let Some(key) = character_key(world, client_id, name) else {
                return;
            };
            key
        }
        PunishmentAffect::Ip => {
            if let Err(reason) = check_ban_ip(&world.cfg.game_server_hosts, name) {
                send_message(world, client_id, "You've entered an incorrect IP address!");
                send_message(world, client_id, &reason);
                return;
            }
            name.to_string()
        }
        _ => name.to_string(),
    };
    if world.punishments.has_punishment(&key, affect, ptype) {
        send_message(
            world,
            client_id,
            "Target is already affected by that punishment.",
        );
        return;
    }
    let by = gm_name(world, object_id);
    engine::start_punishment(
        world,
        key,
        affect,
        ptype,
        engine::expiration_from_minutes(i64::from(minutes)),
        reason,
        by,
    );
    send_message(
        world,
        client_id,
        &format!(
            "Punishment {} have been applied to: {} {name}!",
            ptype.as_str(),
            affect.as_str()
        ),
    );
    punishment_info(world, client_id, Some(name), Some(affect.as_str()));
}

/// Java's IP-affect guard: the key must parse as an address, and may be
/// neither a loopback nor one of the game server's own hosts. `Err` carries
/// the exception message Java prints after "You've entered an incorrect IP
/// address!". `InetAddress.getByName` also resolves a host name: a literal
/// address parses without a lookup; anything else goes to the resolver,
/// blocking the game thread for the lookup as Java blocks its handler (a GM
/// command, rare). The key stays as typed either way.
fn check_ban_ip(game_server_hosts: &[String], key: &str) -> Result<(), String> {
    let addr: std::net::IpAddr = match key.parse() {
        Ok(addr) => addr,
        Err(_) => {
            use std::net::ToSocketAddrs;
            (key, 0)
                .to_socket_addrs()
                .ok()
                .and_then(|mut addrs| addrs.next())
                .map(|a| a.ip())
                .ok_or_else(|| format!("{key}: Name or service not known"))?
        }
    };
    if addr.is_loopback() {
        return Err("You cannot ban any local address!".to_string());
    }
    if game_server_hosts.contains(&addr.to_string()) {
        return Err("You cannot ban your gameserver's address!".to_string());
    }
    Ok(())
}

/// `//punishment_remove <key> <affect> <type>`.
pub(super) fn admin_punishment_remove(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
) {
    let tokens = space_tokens(full);
    let (Some(&name), Some(&af), Some(&ty)) = (tokens.get(1), tokens.get(2), tokens.get(3)) else {
        send_message(world, client_id, "Not enough data specified!");
        return;
    };
    let (Some(affect), Some(ptype)) = (
        PunishmentAffect::from_name(af),
        PunishmentType::from_name(ty),
    ) else {
        send_message(
            world,
            client_id,
            "Incorrect value specified for affect/punishment type!",
        );
        return;
    };
    let key = if affect == PunishmentAffect::Character {
        let Some(key) = character_key(world, client_id, name) else {
            return;
        };
        key
    } else {
        name.to_string()
    };
    if !world.punishments.has_punishment(&key, affect, ptype) {
        send_message(
            world,
            client_id,
            "Target is not affected by that punishment!",
        );
        return;
    }
    let by = gm_name(world, object_id);
    engine::lift_punishment(world, &key, affect, ptype, &by);
    send_message(
        world,
        client_id,
        &format!(
            "Punishment {} have been stopped to: {} {name}!",
            ptype.as_str(),
            affect.as_str()
        ),
    );
    punishment_info(world, client_id, Some(name), Some(affect.as_str()));
}

/// The one-word shortcuts (`//ban_char`, `//ban_acc`, `//ban_hwid`,
/// `//ban_chat`, `//jail`): Java re-enters the console as
/// `admin_punishment_add <key> <affect> <type> 0 <reason>` with the first
/// argument only; no argument does nothing.
pub(super) fn admin_punish_shortcut(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    affect: PunishmentAffect,
    ptype: PunishmentType,
    reason: &str,
) {
    let Some(&key) = space_tokens(full).get(1) else {
        return;
    };
    let cmd = format!(
        "admin_punishment_add {key} {} {} 0 {reason}",
        affect.as_str(),
        ptype.as_str()
    );
    admin_punishment_add(world, client_id, object_id, &cmd);
}

/// The matching un-shortcuts (`//unban_char`, `//unban_acc`, `//unban_hwid`,
/// `//unban_chat`, `//unjail`) → `admin_punishment_remove`.
pub(super) fn admin_unpunish_shortcut(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    affect: PunishmentAffect,
    ptype: PunishmentType,
) {
    let Some(&key) = space_tokens(full).get(1) else {
        return;
    };
    let cmd = format!(
        "admin_punishment_remove {key} {} {}",
        affect.as_str(),
        ptype.as_str()
    );
    admin_punishment_remove(world, client_id, object_id, &cmd);
}

// --- `ChatAdmin` voiced `.banchat` / `.unbanchat` ----------------------------
//
// Not `AdminPunishment`: the voiced handler has its own checks and replies.

/// `voiced/ChatAdmin.onCommand` — `.banchat`/`.chatban name [minutes]` and
/// `.unbanchat`/`.chatunban name`.
///
/// Java first asks `AdminData.hasAccess(command, …)` with the bare command
/// (`AdminCommands.xml` lists `banchat`, `chatban`, `unbanchat` and `chatunban`
/// at level 30) and returns silently on failure, so an ordinary player's line
/// does nothing at all. The name goes through `CharInfoTable.getIdByName`
/// ("Player not found!" for an unknown one), then the player must be online.
/// The replies are `sendSysMessage`, a plain message on this dist.
///
/// J, fixed: Java bans for `now + minutes · 60000`, so `.banchat name` with no
/// minutes ("chat banned forever") ends the moment it starts; here no minutes
/// is a permanent ban, as the reply says.
pub(crate) fn voiced_chat_admin(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    params: Option<&str>,
) {
    let access_level = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.access_level);
    // Java asks `hasAccess(command, …)` with the bare name, but rights are
    // keyed `"admin_" + command`: the lookup misses and only the highest
    // level passes, though AdminCommands.xml grants `banchat` & co. at 30
    // (J, fixed: the right is read under its real key).
    let right = format!("admin_{command}");
    if !world.data.admin.has_access(&right, access_level) {
        return;
    }
    let ban = matches!(command, "banchat" | "chatban");
    let Some(params) = params else {
        let usage = if ban {
            "Usage: .banchat name [minutes]"
        } else {
            "Usage: .unbanchat name"
        };
        send_message(world, client_id, usage);
        return;
    };
    let mut tokens = params
        .split([' ', '\t', '\n', '\r', '\u{c}'])
        .filter(|t| !t.is_empty());
    let Some(name) = tokens.next() else {
        return;
    };
    // `StringUtil.isNumeric` then `Integer.parseInt`: digits only, and a value
    // past `int` (where Java throws) bans for nothing longer than `int` allows.
    let minutes: i64 = match tokens.next() {
        Some(t) if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) => {
            t.parse::<i32>().map_or(i64::from(i32::MAX), i64::from)
        }
        _ => 0,
    };
    let Some(target) = crate::game_loop::mail::char_id_by_name(world, name) else {
        send_message(world, client_id, "Player not found!");
        return;
    };
    let Some((target_name, target_level, target_gm)) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| (p.name.clone(), p.access_level, p.is_gm(&world.data)))
    else {
        send_message(world, client_id, "Player not online!");
        return;
    };
    let by = gm_name(world, object_id);
    if ban {
        if engine::is_chat_banned(world, target) {
            send_message(world, client_id, "Player is already punished!");
            return;
        }
        if target == object_id {
            send_message(world, client_id, "You can't ban yourself!");
            return;
        }
        if target_gm {
            send_message(world, client_id, "You can't ban a GM!");
            return;
        }
        if world.data.admin.has_access(&right, target_level) {
            send_message(world, client_id, "You can't ban moderator!");
            return;
        }
        engine::start_punishment(
            world,
            target.to_string(),
            PunishmentAffect::Character,
            PunishmentType::ChatBan,
            engine::expiration_from_minutes(minutes),
            "Chat banned by moderator".to_string(),
            by.clone(),
        );
        let reply = if minutes > 0 {
            format!("Player {target_name} chat banned for {minutes} minutes.")
        } else {
            format!("Player {target_name} chat banned forever.")
        };
        send_message(world, client_id, &reply);
        crate::game_loop::helpers::send_text(
            world,
            target,
            &format!("Chat banned by moderator {by}"),
        );
        engine::set_no_chat_visual(world, target, true);
    } else {
        if !engine::is_chat_banned(world, target) {
            send_message(world, client_id, "Player is not chat banned!");
            return;
        }
        engine::stop_character_punishment(world, target, PunishmentType::ChatBan, &by);
        send_message(
            world,
            client_id,
            &format!("Player {target_name} chat unbanned."),
        );
        crate::game_loop::helpers::send_text(
            world,
            target,
            &format!("Chat unbanned by moderator {by}"),
        );
        engine::set_no_chat_visual(world, target, false);
    }
}

// --- Login-ban relay + IP tools (Java `Player.setAccountAccesslevel` +
// `AdminEditChar` find_ip/find_dualbox/tracert, G31 slice 4) -----------------

/// A player's live client IP (`Player.getIPAddress`), or `None` when offline.
fn player_ip(world: &World, object_id: i32) -> Option<String> {
    super::helpers::client_for_player(world, object_id)
        .and_then(|cid| world.clients.get(&cid))
        .map(|cs| cs.addr().ip().to_string())
}

/// Every online player's `(object_id, ip, client id)` (the IP tools' shared
/// scan).
fn online_clients(world: &World) -> Vec<(i32, String, u32)> {
    world
        .clients
        .values()
        .filter_map(|cs| match cs {
            ClientSession::InGame(s) => Some((
                s.player_object_id(),
                cs.addr().ip().to_string(),
                cs.client_id(),
            )),
            _ => None,
        })
        .collect()
}

/// IPs with `threshold` or more online characters, most-populous first (Java
/// `findDualbox`). `strict` is `findDualboxStrict`: characters count together
/// only when their route traces (`IpPack`) match too, so one IP can show more
/// than once.
pub(crate) fn dualbox_ips(world: &World, threshold: usize, strict: bool) -> Vec<(String, usize)> {
    type Key = (String, Option<[[u8; 4]; 5]>);
    let mut counts: rustc_hash::FxHashMap<Key, usize> = rustc_hash::FxHashMap::default();
    for (_, ip, client_id) in online_clients(world) {
        let trace = strict
            .then(|| world.client_tracerts.get(&client_id).copied())
            .flatten();
        *counts.entry((ip, trace)).or_default() += 1;
    }
    let mut hits: Vec<(String, usize)> = counts
        .into_iter()
        .filter(|(_, c)| *c >= threshold)
        .map(|((ip, _), c)| (ip, c))
        .collect();
    hits.sort_by_key(|b| std::cmp::Reverse(b.1));
    hits
}

/// Relay an account's new access level to the login server (Java
/// `Player.setAccountAccesslevel` → `LoginServerThread.sendAccessLevel`), and
/// record who did it: the login server only learns which game server asked.
fn relay_account_access(world: &World, client_id: u32, account: &str, level: i32) {
    let by = client_name(world, client_id);
    engine::record_access_level(PunishmentAffect::Account, account, level, &by);
    let _ = world.login.link.send(
        network::loginlink::LoginLinkCommand::SetAccountAccessLevel {
            account: account.to_string(),
            level,
        },
    );
}

/// `//login_ban <account>` — ban an account at the login server (relay access
/// level −1), and kick anyone on it who is currently online. This is the
/// login-link ban, distinct from the game-side `//ban_acc` punishment.
pub(super) fn admin_login_ban(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(account) = args.first() else {
        send_message(world, client_id, "Usage: //login_ban <account>");
        return;
    };
    relay_account_access(world, client_id, account, -1);
    // Kick any online characters on that account (Java sets the LS level; we
    // also drop live sessions so the ban bites immediately, not just next login).
    let online: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world
                .objects
                .get_component::<Player>(oid)
                .is_some_and(|p| p.account == *account)
        })
        .collect();
    for oid in online {
        disconnect_player(world, oid);
    }
    send_message(
        world,
        client_id,
        &format!("Login ban relayed for account '{account}'."),
    );
}

/// `//login_unban <account>` — restore an account at the login server (relay
/// access level 0).
pub(super) fn admin_login_unban(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(account) = args.first() else {
        send_message(world, client_id, "Usage: //login_unban <account>");
        return;
    };
    relay_account_access(world, client_id, account, 0);
    send_message(
        world,
        client_id,
        &format!("Login ban lifted for account '{account}'."),
    );
}

/// `AdminEditChar.findCharactersPerIp`: `//find_ip <a.b.c.d>` (or the word
/// `disconnected`, for the detached sessions — the port's offline traders) as
/// `ipfind.htm`, at most 21 rows. Anything else is Java's caught exception:
/// the usage line and the character list.
pub(super) fn admin_find_ip(world: &mut World, client_id: u32, full: &str) {
    let Some(ip) = tail(full, 14).filter(|ip| *ip == "disconnected" || is_ipv4(ip)) else {
        send_message(world, client_id, "Usage: //find_ip <www.xxx.yyy.zzz>");
        super::editchar::find::admin_character_list(world, client_id, 0);
        return;
    };
    let disconnected = ip == "disconnected";
    let mut rows = String::new();
    let mut found = 0;
    for oid in super::editchar::find::online_players(world) {
        let matches = if disconnected {
            crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid)
        } else {
            player_ip(world, oid).is_some_and(|pip| pip == ip)
        };
        if !matches {
            continue;
        }
        if let Some(p) = world.objects.get_component::<Player>(&oid) {
            rows.push_str(&super::editchar::find::char_row(world, p));
        }
        found += 1;
        if found > 20 {
            break;
        }
    }
    let (number, end) = match found {
        0 => ("0".to_string(), "s. Maybe they got d/c? :)"),
        n if n > 20 => (
            format!(" more than {n}"),
            "s.<br>In order to avoid you a client crash I won't <br1>display results beyond the 20th character.",
        ),
        1 => ("1".to_string(), "."),
        n => (n.to_string(), "s."),
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "ipfind.htm",
        &[
            ("results", rows),
            ("ip", ip.to_string()),
            ("number", number),
            ("end", end.to_string()),
        ],
    );
}

/// Java's dotted-quad regex: four 0–255 parts without leading zeros.
fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 3
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u16>().is_ok_and(|v| v <= 255)
        })
}

/// `AdminEditChar`'s `//find_dualbox [n]` / `//strict_find_dualbox [n]` — the
/// IPs with `n` or more online characters (default 2) on `dualbox.htm`, each a
/// `admin_find_ip` link. A number below 1 is refused with the usage line; a
/// non-number keeps the default.
///
/// The strict search groups by IP *and* the client's route trace; the panel
/// says which one it is (`%strict%`), or its footer buttons would run the
/// other.
pub(super) fn admin_find_dualbox(world: &mut World, client_id: u32, full: &str, strict: bool) {
    let offset = if strict { 26 } else { 19 };
    let mut threshold = 2;
    if let Some(n) = tail(full, offset).and_then(|v| v.parse::<i32>().ok()) {
        if n < 1 {
            send_message(
                world,
                client_id,
                if strict {
                    "Usage: //strict_find_dualbox [number > 0]"
                } else {
                    "Usage: //find_dualbox [number > 0]"
                },
            );
            return;
        }
        threshold = n;
    }
    let hits = dualbox_ips(world, threshold as usize, strict);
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

/// `AdminEditChar`'s `//tracert [name]` — the named or targeted player's
/// connection route: the five hops the client reported at `EnterWorld`
/// (`getTrace`), one `Hop<i>: a.b.c.d` line each.
pub(super) fn admin_tracert(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    };
    let Some(target) = target else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    match super::helpers::client_for_player(world, target) {
        Some(cid) => {
            let trace = world.client_tracerts.get(&cid).copied().unwrap_or_default();
            for (i, hop) in trace.iter().enumerate() {
                let line = format!("Hop{i}: {}.{}.{}.{}", hop[0], hop[1], hop[2], hop[3]);
                send_message(world, client_id, &line);
            }
        }
        None if crate::game_loop::commerce::offline_trade::is_offline_trader(world, target) => {
            send_message(world, client_id, "Client is detached.");
        }
        None => send_message(world, client_id, "Client is null."),
    }
}

/// `AdminHwid`'s `//hwid` / `//hwinfo` — the targeted player's hardware report
/// on `charhwinfo.htm`. Java reads no name argument and is silent when there
/// is no player target, no client or no hardware info.
pub(super) fn admin_hwid(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        return;
    };
    let Some(hw) = super::helpers::client_for_player(world, target)
        .and_then(|cid| world.hwids.get(&cid))
        .cloned()
    else {
        return;
    };
    let name = player_name_or_empty(world, target);
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charhwinfo.htm",
        &[
            ("name", name),
            // The client's own strings: text, never markup.
            ("macAddress", super::helpers::html_text(&hw.mac_address)),
            ("windowsPlatformId", hw.windows_platform_id.to_string()),
            ("windowsMajorVersion", hw.windows_major_version.to_string()),
            ("windowsMinorVersion", hw.windows_minor_version.to_string()),
            ("windowsBuildNumber", hw.windows_build_number.to_string()),
            ("cpuName", super::helpers::html_text(&hw.cpu_name)),
            ("cpuSpeed", hw.cpu_speed.to_string()),
            ("cpuCoreCount", hw.cpu_core_count.to_string()),
            ("vgaName", super::helpers::html_text(&hw.vga_name)),
            (
                "vgaDriverVersion",
                super::helpers::html_text(&hw.vga_driver_version),
            ),
        ],
    );
}

/// `AdminRepairChar`'s `//repair <name>` / `//restore <name>`: move an
/// offline character to the repair spot, wipe its shortcuts and unequip its
/// items, all on the DB (`RepairCharacter`). Java answers nothing, ever.
///
/// **J, fixed:** Java repairs an online character too, and the live object's
/// next save writes the old position and paperdoll straight back; the port
/// refuses an online character instead (the only reply this command has).
pub(super) fn admin_repair_char(world: &mut World, client_id: u32, args: &[&str]) {
    let [name] = args else {
        return; // `parts.length != 2`
    };
    if find_online_player(world, name).is_some() {
        send_message(
            world,
            client_id,
            &format!("'{name}' is online — repair only affects offline characters."),
        );
        return;
    }
    let _ = world.db.send(db::DbCommand::RepairCharacter {
        char_name: name.to_string(),
    });
}

/// `AdminServerInfo` — `serverinfo.htm`. The JVM heap, thread and collector
/// figures have no Rust counterpart and read `N/A`.
pub(super) fn admin_serverinfo(world: &World, client_id: u32) {
    use data::model::game_time;
    let now = commons::util::now_millis();
    let players = super::editchar::find::online_players(world);
    let all = players.len();
    let offline = players
        .iter()
        .filter(|&&oid| super::helpers::client_for_player(world, oid).is_none())
        .count();
    let gms = players
        .iter()
        .filter(|&&oid| {
            super::helpers::client_for_player(world, oid).is_some()
                && world
                    .objects
                    .get_component::<Player>(&oid)
                    .is_some_and(|p| p.is_gm(&world.data))
        })
        .count();
    let real: rustc_hash::FxHashSet<String> = players
        .iter()
        .filter_map(|&oid| player_ip(world, oid))
        .collect();
    let minutes = game_time::game_time_minutes_at(now);
    let (_, _, _, hour, minute, _) = commons::util::civil_from_millis(now);
    let (h12, ampm) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    // `GameServer.getStartTime()`: the loop has run `tick` beats of 100 ms.
    let up_minutes = world.tick / 600;
    let uptime = format!(
        "{} Days, {} Hours, {} Minutes",
        up_minutes / 1440,
        (up_minutes / 60) % 24,
        up_minutes % 60
    );
    let na = || "N/A".to_string();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "serverinfo.htm",
        &[
            ("os_name", std::env::consts::OS.to_string()),
            ("os_ver", std::env::consts::ARCH.to_string()),
            (
                "slots",
                format!("{all}/{}", world.cfg.server.maximum_online_users),
            ),
            ("gameTime", format!("{}:{}", minutes / 60, minutes % 60)),
            (
                "dayNight",
                if game_time::is_night_at(now) {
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
            ("serverTime", format!("{h12:02}:{minute:02} {ampm}")),
            ("serverUpTime", uptime),
            ("onlineAll", all.to_string()),
            ("offlineTrade", offline.to_string()),
            ("onlineGM", gms.to_string()),
            ("onlineReal", real.len().to_string()),
            ("usedMem", na()),
            ("freeMem", na()),
            ("totalMem", na()),
            ("live", na()),
            ("nondaemon", na()),
            ("daemon", na()),
            ("peak", na()),
            ("totalstarted", na()),
            ("gcol", na()),
            ("colcount", na()),
            ("coltime", na()),
        ],
    );
}
