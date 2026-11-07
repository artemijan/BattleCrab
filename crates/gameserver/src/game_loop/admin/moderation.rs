//! Moderation & session commands — disconnects (`//kick`,
//! `//character_disconnect`), broadcasts (`//announce`, `//gmchat`), access-level
//! management (`//changelvl`, `//gm`), targeting (`//target`), and
//! `//serverinfo`.

use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{disconnect_player, nth_arg};
use crate::model::Player;
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;

use super::{find_online_player, send_message};

/// `AdminKick`'s `//kick <name>` (or the targeted player) — the clean logout
/// teardown: persist, despawn, and drop the session (Java `Disconnection.of`).
pub(super) fn admin_kick(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    };
    let Some(target) = target else {
        send_message(world, client_id, "Usage: //kick <player name>");
        return;
    };
    disconnect_player(world, target);
}

/// `AdminDisconnect`'s `//character_disconnect` — disconnect the targeted
/// player.
pub(super) fn admin_character_disconnect(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        send_message(world, client_id, "Select a player first.");
        return;
    };
    disconnect_player(world, target);
}

/// `AdminAnnouncements`'s `//announce <message>` — broadcast to every online
/// player. Java sends a `ChatType.ANNOUNCEMENT` `CreatureSay`; we send it as a
/// system-message text line (documented simplification — the announce chat
/// type isn't wired yet).
pub(super) fn admin_announce(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        send_message(world, client_id, "Usage: //announce <message>");
        return;
    }
    let packet = server_packets::system_message_with(
        sm_ids::S1_TEXT,
        &[server_packets::SmParam::Text(
            super::gm_util::with_announcer_name(world, object_id, args.join(" ")),
        )],
    );
    world.broadcast_to_all_online(&packet);
}

/// `AdminGmChat`'s `//gmchat <message>` — broadcast to every online GM
/// (`AdminData.broadcastToGMs`, `ChatType.ALLIANCE`).
pub(super) fn admin_gmchat(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        send_message(world, client_id, "Usage: //gmchat <message>");
        return;
    }
    let text = args.join(" ");
    let Some(name) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
    else {
        return;
    };
    // Java passes a null sender (object id 0); the name carries the display.
    let say = server_packets::creature_say(
        0,
        crate::enums::ChatType::Alliance,
        &name,
        &text,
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

/// `AdminChangeAccessLevel`'s `//changelvl <level>` (target/self) or
/// `//changelvl <name> <level>` — set a character's GM access level. The
/// change is applied in memory (colors + is_gm) and persisted immediately (Java
/// `setAccessLevel(updateInDb=true)`). This sets the *character* access level;
/// the login-server account-level relay is `//login_ban` (G31 slice 4).
pub(super) fn admin_changelvl(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let (target, level) = match args {
        [level_str] => {
            let Some(level) = level_str.parse::<i32>().ok() else {
                send_message(
                    world,
                    client_id,
                    "Usage: //changelvl <level> | //changelvl <name> <level>",
                );
                return;
            };
            let target = target::current_player(world, object_id).unwrap_or(object_id);
            (target, level)
        }
        [name, level_str] => {
            let Some(target) = find_online_player(world, name) else {
                send_message(world, client_id, &format!("Player '{name}' is not online."));
                return;
            };
            let Some(level) = level_str.parse::<i32>().ok() else {
                send_message(world, client_id, "Usage: //changelvl <name> <level>");
                return;
            };
            (target, level)
        }
        _ => {
            send_message(
                world,
                client_id,
                "Usage: //changelvl <level> | //changelvl <name> <level>",
            );
            return;
        }
    };
    // Java `AdminData.getAccessLevel(level) != null` — the tier must exist.
    if world.data.admin.access_level(level).level != level {
        send_message(
            world,
            client_id,
            &format!("Access level {level} does not exist."),
        );
        return;
    }
    set_access(world, target, level, true);
    send_message(world, client_id, &format!("Access level set to {level}."));
}

/// `AdminGm`'s `//gm` — deactivate the caller's own GM access for this session
/// (Java `setAccessLevel(0, broadcast=true, updateInDb=false)`), not persisted.
pub(super) fn admin_gm(world: &mut World, client_id: u32, object_id: i32) {
    set_access(world, object_id, 0, false);
    send_message(world, client_id, "GM access deactivated for this session.");
}

/// Apply an access-level change: level + name/title colors in memory, an
/// optional immediate DB persist, and a UserInfo rebroadcast (colors changed).
fn set_access(world: &mut World, target: i32, level: i32, persist: bool) {
    let (name_color, title_color) = {
        let al = world.data.admin.access_level(level);
        (al.name_color, al.title_color)
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.access_level = level;
        p.name_color = name_color;
        p.title_color = title_color;
    }
    if persist {
        let _ = world.db.send(crate::db::DbCommand::SetAccessLevel {
            char_id: target,
            level,
        });
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `AdminTarget`'s `//target <name>` — select a player by name (reuses the
/// normal targeting flow, including its Z-distance guard).
pub(super) fn admin_target(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(name) = args.first() else {
        send_message(world, client_id, "Usage: //target <player name>");
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_message(world, client_id, &format!("Player '{name}' is not online."));
        return;
    };
    super::target::set_target(world, client_id, object_id, Some(target));
}

/// `AdminPunishment`'s `//jail <name> [minutes]` — jail an online player
/// (Java's `admin_jail` fixes CHARACTER/JAIL; the optional minutes come from the
/// underlying `admin_punishment_add`, `0`/omitted = forever). The character's
/// object id is the punishment key, so it survives relog.
pub(super) fn admin_jail(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(name) = args.first() else {
        send_message(world, client_id, "Usage: //jail <player name> [minutes]");
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_message(world, client_id, &format!("Player '{name}' is not online."));
        return;
    };
    let minutes = nth_arg::<i64>(args, 1).unwrap_or(0);
    let by = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "System".to_string());
    let applied = super::super::moderation::punishment::jail_character(
        world,
        target,
        minutes,
        "Jailed by admin".to_string(),
        by,
    );
    if applied {
        send_message(
            world,
            client_id,
            &format!("Player '{name}' has been jailed."),
        );
    } else {
        send_message(
            world,
            client_id,
            "Target is already affected by that punishment.",
        );
    }
}

/// `AdminPunishment`'s `//unjail <name>` — release a jailed player.
pub(super) fn admin_unjail(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(name) = args.first() else {
        send_message(world, client_id, "Usage: //unjail <player name>");
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_message(world, client_id, &format!("Player '{name}' is not online."));
        return;
    };
    if super::super::moderation::punishment::unjail_character(world, target) {
        send_message(
            world,
            client_id,
            &format!("Player '{name}' has been released."),
        );
    } else {
        send_message(world, client_id, &format!("Player '{name}' is not jailed."));
    }
}

// --- Ban / chat-ban / party-ban (Java `AdminPunishment`, G31 slice 2) --------

use crate::game_loop::combat::target;
use crate::model::punishment::{PunishmentAffect, PunishmentType};

/// The GM's display name for the `punishedBy` field.
fn gm_name(world: &World, object_id: i32) -> String {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "System".to_string())
}

/// Resolve a character target for the un-ban commands: an online player by name,
/// else a raw numeric char id — so a kicked/offline ban can still be lifted
/// (this port has no offline name→id table like Java's `CharInfoTable`).
fn resolve_char(world: &World, arg: &str) -> Option<i32> {
    find_online_player(world, arg).or_else(|| arg.parse::<i32>().ok())
}

/// The stored key of a punishment: CHARACTER keys go by char id (Java
/// `findCharId` swap), every other affect keys on the raw string. `None` means
/// the character name/id did not resolve.
fn punishment_key(world: &World, key: &str, affect: PunishmentAffect) -> Option<String> {
    if affect == PunishmentAffect::Character {
        resolve_char(world, key).map(|id| id.to_string())
    } else {
        Some(key.to_string())
    }
}

/// Shared body for `//ban` / `//chatban` / `//partyban` on an online character.
fn char_punish(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    ptype: PunishmentType,
    verb: &str,
) {
    let Some(name) = args.first() else {
        send_message(
            world,
            client_id,
            &format!("Usage: //{verb} <player name> [minutes]"),
        );
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_message(world, client_id, &format!("Player '{name}' is not online."));
        return;
    };
    let minutes = nth_arg::<i64>(args, 1).unwrap_or(0);
    let by = gm_name(world, object_id);
    let applied = super::super::moderation::punishment::start_punishment(
        world,
        target.to_string(),
        PunishmentAffect::Character,
        ptype,
        super::super::moderation::punishment::expiration_from_minutes(minutes),
        format!("{verb} by admin"),
        by,
    );
    if applied {
        send_message(
            world,
            client_id,
            &format!("Player '{name}' has been {verb}ned."),
        );
    } else {
        send_message(
            world,
            client_id,
            "Target is already affected by that punishment.",
        );
    }
}

/// Shared body for `//unban` / `//chatunban` / `//partyunban`.
fn char_unpunish(
    world: &mut World,
    client_id: u32,
    args: &[&str],
    ptype: PunishmentType,
    verb: &str,
) {
    let Some(arg) = args.first() else {
        send_message(
            world,
            client_id,
            &format!("Usage: //{verb} <player name | char id>"),
        );
        return;
    };
    let Some(target) = resolve_char(world, arg) else {
        send_message(
            world,
            client_id,
            &format!(
                "'{arg}' is not online — pass the character id to lift an offline punishment."
            ),
        );
        return;
    };
    if super::super::moderation::punishment::stop_character_punishment(world, target, ptype) {
        send_message(world, client_id, &format!("Punishment lifted for '{arg}'."));
    } else {
        send_message(
            world,
            client_id,
            &format!("'{arg}' has no such active punishment."),
        );
    }
}

/// `//ban_char <name> [minutes]` (Java `admin_ban_char`, CHARACTER/BAN) — kicks
/// the player and blocks re-login.
pub(super) fn admin_ban_char(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    char_punish(
        world,
        client_id,
        object_id,
        args,
        PunishmentType::Ban,
        "ban",
    );
}

/// `//unban_char <name | id>`.
pub(super) fn admin_unban_char(world: &mut World, client_id: u32, args: &[&str]) {
    char_unpunish(world, client_id, args, PunishmentType::Ban, "unban");
}

/// `//ban_chat <name> [minutes]` (Java `admin_ban_chat`, CHARACTER/CHAT_BAN).
pub(crate) fn admin_ban_chat(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    char_punish(
        world,
        client_id,
        object_id,
        args,
        PunishmentType::ChatBan,
        "chatban",
    );
}

/// `//unban_chat <name | id>`.
pub(crate) fn admin_unban_chat(world: &mut World, client_id: u32, args: &[&str]) {
    char_unpunish(world, client_id, args, PunishmentType::ChatBan, "chatunban");
}

/// `//ban_party <name> [minutes]` (CHARACTER/PARTY_BAN) — a port convenience;
/// Java only sets PARTY_BAN through the generic `admin_punishment_add` flow.
pub(super) fn admin_ban_party(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    char_punish(
        world,
        client_id,
        object_id,
        args,
        PunishmentType::PartyBan,
        "partyban",
    );
}

/// `//unban_party <name | id>`.
pub(super) fn admin_unban_party(world: &mut World, client_id: u32, args: &[&str]) {
    char_unpunish(
        world,
        client_id,
        args,
        PunishmentType::PartyBan,
        "partyunban",
    );
}

/// `//ban_acc <account> [minutes]` (Java `admin_ban_acc`, ACCOUNT/BAN).
pub(super) fn admin_ban_acc(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(account) = args.first() else {
        send_message(world, client_id, "Usage: //ban_acc <account> [minutes]");
        return;
    };
    let minutes = nth_arg::<i64>(args, 1).unwrap_or(0);
    let by = gm_name(world, object_id);
    let applied = super::super::moderation::punishment::start_punishment(
        world,
        account.to_string(),
        PunishmentAffect::Account,
        PunishmentType::Ban,
        super::super::moderation::punishment::expiration_from_minutes(minutes),
        "ban by admin".to_string(),
        by,
    );
    if applied {
        send_message(
            world,
            client_id,
            &format!("Account '{account}' has been banned."),
        );
    } else {
        send_message(world, client_id, "That account is already banned.");
    }
}

/// `//unban_acc <account>`.
pub(super) fn admin_unban_acc(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(account) = args.first() else {
        send_message(world, client_id, "Usage: //unban_acc <account>");
        return;
    };
    if super::super::moderation::punishment::stop_punishment(
        world,
        account,
        PunishmentAffect::Account,
        PunishmentType::Ban,
    ) {
        send_message(
            world,
            client_id,
            &format!("Account '{account}' has been unbanned."),
        );
    } else {
        send_message(world, client_id, "That account is not banned.");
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

/// Relay an account's new access level to the login server (Java
/// `Player.setAccountAccesslevel` → `LoginServerThread.sendAccessLevel`).
fn relay_account_access(world: &World, account: &str, level: i32) {
    let _ = world
        .login
        .link
        .send(crate::loginlink::LoginLinkCommand::SetAccountAccessLevel {
            account: account.to_string(),
            level,
        });
}

/// `//login_ban <account>` — ban an account at the login server (relay access
/// level −1), and kick anyone on it who is currently online. This is the
/// login-link ban, distinct from the game-side `//ban_acc` punishment.
pub(super) fn admin_login_ban(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(account) = args.first() else {
        send_message(world, client_id, "Usage: //login_ban <account>");
        return;
    };
    relay_account_access(world, account, -1);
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
    relay_account_access(world, account, 0);
    send_message(
        world,
        client_id,
        &format!("Login ban lifted for account '{account}'."),
    );
}

/// `AdminEditChar`'s `//find_ip <ip>` — list the online characters connected
/// from a given IP.
pub(super) fn admin_find_ip(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(ip) = args.first() else {
        send_message(world, client_id, "Usage: //find_ip <a.b.c.d>");
        return;
    };
    let matches = characters_from_ip(world, ip);
    send_message(world, client_id, &format!("=== Characters from {ip} ==="));
    if matches.is_empty() {
        send_message(world, client_id, "None online.");
        return;
    }
    for oid in matches {
        if let Some(p) = world.objects.get_component::<Player>(&oid) {
            send_message(world, client_id, &format!("{} (Lv {})", p.name, p.level));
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
        send_message(world, client_id, "Usage: //tracert <player name>");
        return;
    };
    let name = player_name_or_empty(world, target);
    // An offline player's session reaches no one: detached, or none for one
    // restored at boot.
    let offline_play = crate::game_loop::automation::offline_play::offline_play(world, target);
    match player_ip(world, target).filter(|_| offline_play.is_none()) {
        Some(ip) => send_message(world, client_id, &format!("{name} — IP {ip}")),
        None if offline_play == Some(crate::model::OfflinePlay::Detached) => {
            send_message(world, client_id, "Client is detached.")
        }
        None => send_message(world, client_id, "Client is null."),
    }
}

/// `AdminGmChat`'s `//snoop <name>` (Java `AdminGmChat.snoop`, G31): begin
/// eavesdropping on a player's chat — their outgoing lines are mirrored to this
/// GM by a `Snoop` packet until they log out.
pub(super) fn admin_snoop(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    };
    let Some(target) = target else {
        send_message(world, client_id, "Usage: //snoop <player name>");
        return;
    };
    if target == object_id {
        send_message(world, client_id, "You cannot snoop yourself.");
        return;
    }
    // Java `player.addSnooper(gm)` + `gm.addSnooped(player)` (both dedupe).
    if let Some(t) = world.objects.get_component_mut::<Player>(&target)
        && !t.snoop_listeners.contains(&object_id)
    {
        t.snoop_listeners.push(object_id);
    }
    let name = player_name_or_empty(world, target);
    if let Some(gm) = world.objects.get_component_mut::<Player>(&object_id)
        && !gm.snooped.contains(&target)
    {
        gm.snooped.push(target);
    }
    send_message(world, client_id, &format!("Now snooping '{name}'."));
}

/// `AdminHwid`'s `//hwid`/`//hwinfo` (Java, G31): show a target's client
/// hardware fingerprint. Java renders `hwid.htm`; the port sends text lines.
/// Empty unless `EnableHardwareInfo` is on and the client volunteered it.
pub(super) fn admin_hwid(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target = match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    };
    let Some(target) = target else {
        send_message(world, client_id, "Select a player first.");
        return;
    };
    let hw = super::helpers::client_for_player(world, target).and_then(|cid| world.hwids.get(&cid));
    let Some(hw) = hw else {
        send_message(world, client_id, "No hardware info for that player.");
        return;
    };
    send_message(world, client_id, "=== Hardware Info ===");
    send_message(world, client_id, &format!("MAC: {}", hw.mac_address));
    send_message(
        world,
        client_id,
        &format!(
            "Windows: {}.{}.{} (platform {})",
            hw.windows_major_version,
            hw.windows_minor_version,
            hw.windows_build_number,
            hw.windows_platform_id
        ),
    );
    send_message(
        world,
        client_id,
        &format!(
            "CPU: {} @ {} MHz x{}",
            hw.cpu_name, hw.cpu_speed, hw.cpu_core_count
        ),
    );
    send_message(
        world,
        client_id,
        &format!("VGA: {} ({})", hw.vga_name, hw.vga_driver_version),
    );
}

/// `AdminRepairChar`'s `//repair <name>` / `//restore <name>` (Java, G33): unstick
/// a broken **offline** character — teleport to Giran, wipe its shortcuts, and
/// un-equip all items. Runs entirely on the DB (`RepairCharacter`). Refused for
/// an online character (the memory-first autosave would overwrite the fix — a
/// documented improvement over Java's racy version).
pub(super) fn admin_repair_char(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(name) = args.first() else {
        send_message(world, client_id, "Usage: //repair <character name>");
        return;
    };
    if find_online_player(world, name).is_some() {
        send_message(
            world,
            client_id,
            &format!("'{name}' is online — repair only affects offline characters."),
        );
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::RepairCharacter {
        char_name: name.to_string(),
    });
    send_message(
        world,
        client_id,
        &format!("Repair queued for offline character '{name}'."),
    );
}

/// `AdminServerInfo` — Java opens an HTML window; we send the key figures as
/// text lines (a documented G13.A simplification; the HTML build waits for the
/// admin-menu work in G13.B).
pub(super) fn admin_serverinfo(world: &World, client_id: u32) {
    let online = world
        .clients
        .values()
        .filter(|c| matches!(c, ClientSession::InGame(_)))
        .count();
    send_message(world, client_id, "=== Server Info ===");
    send_message(world, client_id, &format!("Online players: {online}"));
    send_message(world, client_id, &format!("Server tick: {}", world.tick));
}

// ---------------------------------------------------------------------------
// `AdminPunishment` panel (category-4 sweep): the generic punishment console
// over the same `punishment::start/stop_punishment` engine the plain commands
// use.
// ---------------------------------------------------------------------------

const PUNISHMENT_TYPES: &str = "BAN;CHAT_BAN;PARTY_BAN;JAIL";
const PUNISHMENT_AFFECTS: &str = "ACCOUNT;CHARACTER;IP;HWID";

/// Millis-epoch expiration → the panel's display string. Java renders a
/// formatted date; without a date-time dependency the panel shows the
/// remaining minutes, which is what a GM actually reads off it.
fn format_expiration(expiration: i64) -> String {
    if expiration <= 0 {
        return "never".to_string();
    }
    let left = (expiration - commons::util::now_millis()) / 60_000;
    format!("in {} min", left.max(0))
}

/// `//punishment` — the console (`punishment.htm`), `//punishment info <key>
/// <affect>` — active punishments of one key (`punishment-info.htm`), and
/// `//punishment player [name]` — the per-player quick page
/// (`punishment-player.htm`).
pub(super) fn admin_punishment(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    match args.first().copied() {
        None => super::menu::show_admin_html_replace(
            world,
            client_id,
            "punishment.htm",
            &[
                ("punishments", PUNISHMENT_TYPES.to_string()),
                ("affects", PUNISHMENT_AFFECTS.to_string()),
            ],
        ),
        Some("info") => {
            let (Some(&key), Some(&af)) = (args.get(1), args.get(2)) else {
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
            let Some(key) = punishment_key(world, key, affect) else {
                send_message(world, client_id, &format!("Player '{key}' not found."));
                return;
            };
            let mut rows = String::new();
            for ptype in [
                PunishmentType::Ban,
                PunishmentType::ChatBan,
                PunishmentType::PartyBan,
                PunishmentType::Jail,
            ] {
                if let Some(p) = world.punishments.get(&key, affect, ptype) {
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>{}</td><td><a action=\"bypass -h \
                         admin_punishment_remove {key} {} {}\">Remove</a></td></tr>",
                        ptype.as_str(),
                        format_expiration(p.expiration),
                        affect.as_str(),
                        ptype.as_str(),
                    ));
                }
            }
            if rows.is_empty() {
                rows = "<tr><td>None</td><td></td><td></td></tr>".to_string();
            }
            super::menu::show_admin_html_replace(
                world,
                client_id,
                "punishment-info.htm",
                &[
                    ("affect_type", af.to_string()),
                    ("player_name", key),
                    ("affects", PUNISHMENT_AFFECTS.to_string()),
                    ("punishments", rows),
                ],
            );
        }
        Some("player") => {
            let target = args
                .get(1)
                .and_then(|name| find_online_player(world, name))
                .or_else(|| target::current_player(world, object_id));
            let Some(target) = target else {
                send_message(world, client_id, "You must target player!");
                return;
            };
            let (name, account) = world
                .objects
                .get_component::<Player>(&target)
                .map(|p| (p.name.clone(), p.account.clone()))
                .unwrap_or_default();
            let ip = player_ip(world, target).unwrap_or_else(|| "Unknown".to_string());
            let hwid = super::helpers::client_for_player(world, target)
                .and_then(|cid| world.hwids.get(&cid))
                .map(|h| h.mac_address.clone())
                .unwrap_or_else(|| "Unknown".to_string());
            super::menu::show_admin_html_replace(
                world,
                client_id,
                "punishment-player.htm",
                &[
                    ("player_name", name.clone()),
                    ("punishments", PUNISHMENT_TYPES.to_string()),
                    ("acc", account),
                    ("char", name),
                    ("ip", ip),
                    ("hwid", hwid),
                ],
            );
        }
        _ => send_message(world, client_id, "Usage: //punishment [info|player]"),
    }
}

/// `//punishment_add <key> <affect> <type> <minutes> <reason…>` — Java
/// `admin_punishment_add`; `-1`/`0` minutes = forever.
pub(super) fn admin_punishment_add(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let (Some(&key), Some(&af), Some(&ty), Some(&exp)) =
        (args.first(), args.get(1), args.get(2), args.get(3))
    else {
        send_message(world, client_id, "Please fill all the fields!");
        return;
    };
    let Ok(minutes) = exp.parse::<i64>() else {
        send_message(
            world,
            client_id,
            "Incorrect value specified for expiration time!",
        );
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
    let reason = args[4..]
        .join(" ")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if reason.is_empty() {
        send_message(world, client_id, "Please fill all the fields!");
        return;
    }
    let Some(key) = punishment_key(world, key, affect) else {
        send_message(world, client_id, &format!("Player '{key}' not found."));
        return;
    };
    let expiration = super::super::moderation::punishment::expiration_from_minutes(minutes.max(0));
    let by = gm_name(world, object_id);
    if super::super::moderation::punishment::start_punishment(
        world,
        key.clone(),
        affect,
        ptype,
        expiration,
        reason,
        by,
    ) {
        send_message(
            world,
            client_id,
            &format!("Punishment {ty} added for {af} {key}."),
        );
    } else {
        send_message(world, client_id, "That punishment is already in effect.");
    }
}

/// `//punishment_remove <key> <affect> <type>` — Java `admin_punishment_remove`.
pub(super) fn admin_punishment_remove(world: &mut World, client_id: u32, args: &[&str]) {
    let (Some(&key), Some(&af), Some(&ty)) = (args.first(), args.get(1), args.get(2)) else {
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
    // Removal is lenient: an unresolvable name falls back to the raw key.
    let key = punishment_key(world, key, affect).unwrap_or_else(|| key.to_string());
    if super::super::moderation::punishment::stop_punishment(world, &key, affect, ptype) {
        send_message(world, client_id, &format!("Punishment {ty} removed."));
    } else {
        send_message(world, client_id, "No such punishment is in effect.");
    }
}

/// `AdminMenu`'s `//ban_menu <name> [min]` / `//unban_menu <name>` — run the
/// character ban/unban, then put the char-manage panel back up.
pub(super) fn admin_ban_menu(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if !args.is_empty() {
        admin_ban_char(world, client_id, object_id, args);
    }
    super::menu::show_admin_html(world, client_id, "charmanage.htm");
}

pub(super) fn admin_unban_menu(world: &mut World, client_id: u32, args: &[&str]) {
    if !args.is_empty() {
        admin_unban_char(world, client_id, args);
    }
    super::menu::show_admin_html(world, client_id, "charmanage.htm");
}
