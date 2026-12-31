//! Punishment runtime (G31) — port of Java `PunishmentManager` +
//! `PunishmentTask` + the punishment handlers. This slice covers the boot load,
//! the JAIL effect (confine a player to the GM prison and release on
//! `//unjail`/expiry), and the login re-apply + JailZone keep-in. Ban /
//! chat-ban / party-ban reuse the same model in later slices.

use crate::game_loop::time::TICKS_PER_SECOND;
use tracing::info;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::punishment::{
    IllegalActionPunishment, Punishment, PunishmentAffect, PunishmentType,
};
use db::DbCommand;

use crate::game_loop::helpers::{client_for_player, player};

/// Java `JailZone.JAIL_IN_LOC` — where a jailed player is teleported.
const JAIL_IN_LOC: (i32, i32, i32) = (-114356, -249645, -2984);
/// Java `JailZone.JAIL_OUT_LOC` — where a released player is teleported.
const JAIL_OUT_LOC: (i32, i32, i32) = (17836, 170178, -3507);

/// Boot restore (Java `PunishmentManager.load`), driven by
/// `DbEvent::PunishmentsLoaded`: seed the id allocator and register every active
/// punishment. Timed punishments re-arm their expiry timer so they lift on
/// schedule even across a restart. No players are online at boot, so the JAIL
/// effect is (re-)applied per-player on enter-world instead ([`on_enter_world`]).
pub(crate) fn on_loaded(world: &mut World, next_id: i32, punishments: Vec<Punishment>) {
    world.punishments.next_id = next_id.max(1);
    let count = punishments.len();
    let now = commons::util::now_millis();
    for task in punishments {
        arm_expiry(world, task.id, task.expiration);
        world.punishments.add(task, now);
    }
    info!("PunishmentManager: Loaded {count} active punishments.");
}

/// Arm a timed punishment's expiry (Java `PunishmentTask.startPunishment`'s
/// `ThreadPool.schedule(this, expiration - now)`). Permanent punishments
/// (`expiration == 0`) never expire, so no timer is set.
fn arm_expiry(world: &mut World, punishment_id: i32, expiration: i64) {
    if expiration <= 0 {
        return;
    }
    let now = commons::util::now_millis();
    crate::game_loop::time::schedule_in_ms(
        world,
        expiration - now,
        ScheduledTask::PunishmentExpire { punishment_id },
    );
}

/// A timed punishment's expiry fired (Java `PunishmentTask.run` → `onEnd`): drop
/// the punishment, end its row (expiration = now), and run the release effect. A stale timer
/// (the row already removed by `//unjail`) no-ops.
pub(crate) fn on_expire(world: &mut World, punishment_id: i32) {
    let Some(task) = world.punishments.remove_by_id(punishment_id) else {
        return;
    };
    let _ = world.db.send(DbCommand::ExpirePunishment {
        id: task.id,
        at: commons::util::now_millis(),
    });
    // `PunishmentTask.run` → `PunishmentManager.stopPunishment`, which lifts a
    // ban's access level too.
    set_ban_access_level(world, &task, 0);
    record_punishment(world, "punishment_expire", &task, "system");
    end_effect(world, &task);
}

/// The audit record of a punishment placed or lifted. Not in Java, whose
/// `GMAudit.logAction` covers the GM commands alone and only with `GMAudit` on:
/// here every way into the engine is recorded, the automatic ones too, and
/// always. `target` is a character's name, else the key itself.
fn record_punishment(world: &World, event: &str, task: &Punishment, by: &str) {
    let char_id = match task.affect {
        PunishmentAffect::Character => task.key.parse::<i32>().ok(),
        _ => None,
    };
    let target = char_id
        .map(|id| crate::game_loop::mail::char_name_by_id(world, id))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| task.key.clone());
    commons::audit::record(
        commons::audit::Category::GmAudit,
        serde_json::json!({
            "event": event,
            "source": "game_server",
            "by": by,
            "punishment": task.ptype.as_str(),
            "affect": task.affect.as_str(),
            "target": target,
            "target_oid": char_id,
            "expires_at": (task.expiration > 0).then_some(task.expiration),
            "reason": task.reason,
        }),
    );
}

/// The audit record of an access level set outside a punishment: a negative
/// one is a ban, and any other lifts it. `target` is an account or a
/// character's name.
pub(crate) fn record_access_level(affect: PunishmentAffect, target: &str, level: i32, by: &str) {
    commons::audit::record(
        commons::audit::Category::GmAudit,
        serde_json::json!({
            "event": "access_level",
            "source": "game_server",
            "by": by,
            "affect": affect.as_str(),
            "target": target,
            "level": level,
        }),
    );
}

/// `PunishmentManager.startPunishment`/`stopPunishment`'s BAN arm: an account
/// ban sets the account's access level on the login server (`-1` banned,
/// `0` lifted), a character ban the character's `accessLevel` column.
///
/// Round 16 (J): Java writes the column only, then the ban's own kick stores
/// the online character over it with the level it had in memory, so a ban
/// of an online character never kept its `-1`. The level in memory follows
/// the column here.
fn set_ban_access_level(world: &mut World, task: &Punishment, level: i32) {
    if task.ptype != PunishmentType::Ban {
        return;
    }
    match task.affect {
        PunishmentAffect::Account => {
            let _ = world.login.link.send(
                network::loginlink::LoginLinkCommand::SetAccountAccessLevel {
                    account: task.key.clone(),
                    level,
                },
            );
        }
        PunishmentAffect::Character => {
            let Ok(char_id) = task.key.parse::<i32>() else {
                return;
            };
            let _ = world.db.send(DbCommand::SetAccessLevel { char_id, level });
            if let Some(p) = world.objects.get_component_mut::<Player>(&char_id) {
                p.access_level = level;
            }
            if world.char_access_levels.contains_key(&char_id) {
                world.char_access_levels.insert(char_id, level);
            }
        }
        PunishmentAffect::Ip | PunishmentAffect::Hwid => {}
    }
}

// ---------------------------------------------------------------------------
// Generic punishment engine (Java `PunishmentManager.startPunishment` +
// `PunishmentTask.onStart`/`onEnd` handler dispatch)
// ---------------------------------------------------------------------------

/// Java `admin_punishment_add`: register a new punishment, persist it, arm its
/// expiry, and apply its onStart effect to every affected online player.
/// `expiration` is absolute unix millis, or `0` for forever. Returns `false`
/// if that exact `(key, affect, type)` is already punished (Java's "already
/// affected" guard).
pub(crate) fn start_punishment(
    world: &mut World,
    key: String,
    affect: PunishmentAffect,
    ptype: PunishmentType,
    expiration: i64,
    reason: String,
    punished_by: String,
) -> bool {
    if world.punishments.has_punishment(&key, affect, ptype) {
        return false;
    }
    // `PunishmentTask.startPunishment`: an already expired task is neither
    // stored nor applied, and `PunishmentHolder.addPunishment` keeps it out.
    // J, fixed: Java's `PunishmentManager.startPunishment` still sets a ban's
    // access level to -1 first, with nothing left to lift it.
    if expiration > 0 && commons::util::now_millis() > expiration {
        return true;
    }
    let id = world.punishments.alloc_id();
    let task = Punishment {
        id,
        key: key.clone(),
        affect,
        ptype,
        expiration,
        reason: reason.clone(),
        punished_by: punished_by.clone(),
    };
    let _ = world.db.send(DbCommand::StorePunishment {
        id,
        key,
        affect: affect.as_str().to_string(),
        ptype: ptype.as_str().to_string(),
        expiration,
        reason,
        punished_by,
    });
    set_ban_access_level(world, &task, -1);
    record_punishment(world, "punishment_add", &task, &task.punished_by);
    world
        .punishments
        .add(task.clone(), commons::util::now_millis());
    arm_expiry(world, id, expiration);
    apply_effect(world, &task);
    true
}

/// [`lift_punishment`] by the server itself.
pub(crate) fn stop_punishment(
    world: &mut World,
    key: &str,
    affect: PunishmentAffect,
    ptype: PunishmentType,
) -> bool {
    lift_punishment(world, key, affect, ptype, "system")
}

/// Java `admin_punishment_remove`: drop a punishment, end its row, and run
/// its onEnd effect. `by` is who lifts it, for the audit record. Returns
/// `false` if there was no such punishment.
pub(crate) fn lift_punishment(
    world: &mut World,
    key: &str,
    affect: PunishmentAffect,
    ptype: PunishmentType,
    by: &str,
) -> bool {
    let Some(task) = world.punishments.remove(key, affect, ptype) else {
        return false;
    };
    let _ = world.db.send(DbCommand::ExpirePunishment {
        id: task.id,
        at: commons::util::now_millis(),
    });
    set_ban_access_level(world, &task, 0);
    record_punishment(world, "punishment_remove", &task, by);
    end_effect(world, &task);
    true
}

/// A punishment's onStart effect on every affected online player (Java handler
/// `onStart`). JAIL confines, BAN disconnects, CHAT_BAN informs + refreshes the
/// chat-block icon; PARTY_BAN has no immediate effect (it is a join-time gate).
fn apply_effect(world: &mut World, task: &Punishment) {
    // `BanHandler`'s ACCOUNT arm: `LoginServerThread.getClient(account)` with
    // no player — a session still at character select — is disconnected too.
    if task.ptype == PunishmentType::Ban && task.affect == PunishmentAffect::Account {
        let lobby: Vec<u32> = world
            .clients
            .iter()
            .filter(|(_, cs)| {
                let account = match cs {
                    ClientSession::Authenticated(s) => s.account(),
                    ClientSession::InLobby(s) => s.account(),
                    ClientSession::Entering(s) => s.account(),
                    ClientSession::Connecting(_) | ClientSession::InGame(_) => return false,
                };
                account == task.key
            })
            .map(|(&cid, _)| cid)
            .collect();
        for cid in lobby {
            crate::game_loop::helpers::kick_client(world, cid);
        }
    }
    for oid in players_matching(world, task) {
        match task.ptype {
            PunishmentType::Jail => apply_jail_to_player(world, oid, Some(task)),
            PunishmentType::Ban => crate::game_loop::helpers::disconnect_player(world, oid),
            PunishmentType::ChatBan => apply_chatban_to_player(world, oid, task.expiration),
            PunishmentType::PartyBan => {}
        }
    }
}

/// A punishment's onEnd effect on every affected online player (Java handler
/// `onEnd`). JAIL releases, CHAT_BAN lifts the notice; BAN/PARTY_BAN do nothing.
fn end_effect(world: &mut World, task: &Punishment) {
    for oid in players_matching(world, task) {
        match task.ptype {
            PunishmentType::Jail => remove_jail_from_player(world, oid),
            PunishmentType::ChatBan => remove_chatban_from_player(world, oid),
            PunishmentType::Ban | PunishmentType::PartyBan => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Jail (Java `JailHandler`) — the type-specific wrappers stay for the admin
// layer and the login re-apply.
// ---------------------------------------------------------------------------

/// CHARACTER/JAIL for an online character, `minutes == 0` forever. The admin
/// commands go through `start_punishment`; tests keep this shorthand.
#[cfg(test)]
pub(crate) fn jail_character(
    world: &mut World,
    char_id: i32,
    minutes: i64,
    reason: String,
    punished_by: String,
) -> bool {
    start_punishment(
        world,
        char_id.to_string(),
        PunishmentAffect::Character,
        PunishmentType::Jail,
        expiration_from_minutes(minutes),
        reason,
        punished_by,
    )
}

/// Drop a character's jail (test shorthand, like [`jail_character`]).
#[cfg(test)]
pub(crate) fn unjail_character(world: &mut World, char_id: i32) -> bool {
    stop_punishment(
        world,
        &char_id.to_string(),
        PunishmentAffect::Character,
        PunishmentType::Jail,
    )
}

/// `minutes > 0` → absolute expiry stamp; `0` → forever (Java's `admin_
/// punishment_add`: `exp * 60 * 1000` added to now, `0` left as-is).
pub(crate) fn expiration_from_minutes(minutes: i64) -> i64 {
    if minutes > 0 {
        commons::util::now_millis() + minutes * 60_000
    } else {
        0
    }
}

/// The online players of `account`.
pub(crate) fn players_on_account(world: &World, account: &str) -> Vec<i32> {
    world
        .in_game_player_oids()
        .filter(|&oid| player(world, oid).is_some_and(|p| p.account == account))
        .collect()
}

/// The online players a punishment currently affects (Java handler's per-affect
/// player lookup). For CHARACTER it is the one object id; for ACCOUNT/IP it is
/// every online player on that account/IP.
fn players_matching(world: &World, task: &Punishment) -> Vec<i32> {
    match task.affect {
        PunishmentAffect::Character => task
            .key
            .parse::<i32>()
            .ok()
            .filter(|oid| world.objects.has_component::<Player>(oid))
            .into_iter()
            .collect(),
        PunishmentAffect::Account => players_on_account(world, &task.key),
        PunishmentAffect::Ip => world
            .clients
            .values()
            .filter_map(|cs| match cs {
                ClientSession::InGame(s) if s.addr.ip().to_string() == task.key => {
                    Some(s.player_object_id())
                }
                _ => None,
            })
            .collect(),
        // HWID (G31 slice 5): match the per-connection hardware fingerprint's
        // MAC against the key.
        PunishmentAffect::Hwid => world
            .clients
            .values()
            .filter_map(|cs| match cs {
                ClientSession::InGame(s)
                    if world
                        .hwids
                        .get(&s.client_id)
                        .is_some_and(|h| h.mac_address == task.key) =>
                {
                    Some(s.player_object_id())
                }
                _ => None,
            })
            .collect(),
    }
}

/// The MAC address the player's client reported (`RequestHardWareInfo`), if any.
fn player_hwid(world: &World, object_id: i32) -> Option<String> {
    client_for_player(world, object_id)
        .and_then(|cid| world.hwids.get(&cid))
        .map(|h| h.mac_address.clone())
}

/// Java `JailHandler.applyToPlayer`: mark the player jailed, take them out of
/// any instance and the Olympiad, teleport them into the prison two seconds
/// later, and show `jail_in.htm` with the reason. A punishment being applied
/// (`task`) also names its length; the login re-apply passes none and says
/// nothing more, as Java's `applyToPlayer(null, player)` does.
fn apply_jail_to_player(world: &mut World, player_oid: i32, task: Option<&Punishment>) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.jailed = true;
    }
    // `JailHandler.applyToPlayer`: `setInstance(null)`.
    crate::game_loop::space::instances::leave(world, player_oid);
    crate::game_loop::olympiad::matches::on_jailed(world, player_oid);
    // `ThreadPool.schedule(new TeleportTask(player, JailZone.getLocationIn()),
    // 2000)`.
    let at = world.tick + 2 * TICKS_PER_SECOND;
    world.scheduler.schedule(
        at,
        ScheduledTask::JailTeleport {
            object_id: player_oid,
            into_jail: true,
        },
    );
    let html = crate::game_loop::helpers::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/jail_in.htm", world.data.root),
    )
    .map_or_else(
        || "<html><body>You have been put in jail by an admin.</body></html>".to_string(),
        |content| {
            content
                .replace("%reason%", task.map_or("", |t| t.reason.as_str()))
                .replace("%punishedBy%", task.map_or("", |t| t.punished_by.as_str()))
        },
    );
    crate::game_loop::helpers::send_to_player(
        world,
        player_oid,
        network::server_packets::npc_html_message(0, &html),
    );
    let Some(task) = task else {
        return;
    };
    let left = task.expiration - commons::util::now_millis();
    let text = if left > 0 {
        // "Round up to nearest second to avoid showing 1 second less."
        format!(
            "You've been jailed for {}!",
            commons::util::format_duration((left + 999) / 1000 * 1000)
        )
    } else {
        "You've been jailed forever.".to_string()
    };
    crate::game_loop::helpers::send_text(world, player_oid, &text);
}

/// Java `JailHandler.removeFromPlayer`: clear the flag, teleport the player
/// out of the prison two seconds later, and show `jail_out.htm`.
fn remove_jail_from_player(world: &mut World, player_oid: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.jailed = false;
    }
    let at = world.tick + 2 * TICKS_PER_SECOND;
    world.scheduler.schedule(
        at,
        ScheduledTask::JailTeleport {
            object_id: player_oid,
            into_jail: false,
        },
    );
    let html = crate::game_loop::helpers::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/jail_out.htm", world.data.root),
    )
    .unwrap_or_else(|| {
        "<html><body>You are free for now, respect server rules!</body></html>".to_string()
    });
    crate::game_loop::helpers::send_to_player(
        world,
        player_oid,
        network::server_packets::npc_html_message(0, &html),
    );
}

/// `TeleportTask.run`: `teleToLocation(loc, true)` — the scattering
/// flavour, so a mass jailing does not stack everyone on one tile — for a
/// player still online.
pub(crate) fn run_jail_teleport(world: &mut World, object_id: i32, into_jail: bool) {
    if client_for_player(world, object_id).is_none() {
        return;
    }
    let (x, y, z) = if into_jail { JAIL_IN_LOC } else { JAIL_OUT_LOC };
    crate::game_loop::death::teleport_player_scattered(world, object_id, x, y, z);
}

// ---------------------------------------------------------------------------
// Ban (Java `BanHandler`) + chat-ban (Java `ChatBanHandler`)
// ---------------------------------------------------------------------------

/// Java `ChatBanHandler.applyToPlayer`: "Chat disabled." and the length in
/// hours and minutes (`delay` is the seconds left plus one, so a ban never
/// reads "0 minutes"), or "forever" for a permanent one; then the chat-block
/// icon (`EtcStatusUpdate`, whose mask now reads `is_chat_banned`).
///
/// J, fixed: Java writes "hour's." / "minute's." for the plural and puts a
/// full stop after the hours before " and "; the port writes "2 hours and
/// 5 minutes."
fn apply_chatban_to_player(world: &mut World, player_oid: i32, expiration: i64) {
    let delay = (expiration - commons::util::now_millis()) / 1000 + 1;
    if delay > 0 {
        let hours = delay / 3600;
        let minutes = (delay % 3600) / 60;
        let mut message = "You've been chat banned for ".to_string();
        if hours > 0 {
            message.push_str(&format!("{hours} hour{}", if hours > 1 { "s" } else { "" }));
            message.push_str(if minutes > 0 { " and " } else { "." });
        }
        if minutes > 0 || hours == 0 {
            message.push_str(&format!(
                "{minutes} minute{}.",
                if minutes > 1 { "s" } else { "" }
            ));
        }
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            player_oid,
            network::server_packets::sm_ids::CHAT_DISABLED,
        );
        crate::game_loop::helpers::send_text(world, player_oid, &message);
    } else {
        crate::game_loop::helpers::send_text(world, player_oid, "You've been chat banned forever.");
    }
    refresh_etc_status(world, player_oid);
}

/// Java `ChatBanHandler.removeFromPlayer`: "Chat enabled." and the icon,
/// with `PunishmentTask.onEnd`'s `stopAbnormalVisualEffect(NO_CHAT)`. Java
/// stops the visual only for a CHARACTER chat ban, leaving it on a player
/// whose account, IP or HWID ban ended (J, fixed: every released player).
fn remove_chatban_from_player(world: &mut World, player_oid: i32) {
    set_no_chat_visual(world, player_oid, false);
    crate::game_loop::helpers::send_sm_bare_to_player(
        world,
        player_oid,
        network::server_packets::sm_ids::CHAT_ENABLED,
    );
    refresh_etc_status(world, player_oid);
}

/// Drop a character-affect punishment of `ptype` (the `//un*` commands).
pub(crate) fn stop_character_punishment(
    world: &mut World,
    char_id: i32,
    ptype: PunishmentType,
    by: &str,
) -> bool {
    lift_punishment(
        world,
        &char_id.to_string(),
        PunishmentAffect::Character,
        ptype,
        by,
    )
}

// ---------------------------------------------------------------------------
// Enforcement predicates (Java `Player.isChatBanned` / `isPartyBanned` + the
// character-select ban gate)
// ---------------------------------------------------------------------------

/// The live IP string of a player's client (`Player.getIPAddress`), or "" when
/// offline / unmatched.
fn player_ip(world: &World, object_id: i32) -> String {
    client_for_player(world, object_id)
        .and_then(|cid| world.clients.get(&cid))
        .map(|cs| cs.addr().ip().to_string())
        .unwrap_or_default()
}

/// Java `Player.isChatBanned` — any of the character's affect keys carries an
/// active CHAT_BAN.
pub(crate) fn is_chat_banned(world: &World, object_id: i32) -> bool {
    let account = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.account.clone())
        .unwrap_or_default();
    world.punishments.player_has(
        PunishmentType::ChatBan,
        object_id,
        &account,
        &player_ip(world, object_id),
        player_hwid(world, object_id).as_deref(),
    )
}

/// Java `Player.isPartyBanned` — **CHARACTER-affect only** (unlike the others).
pub(crate) fn is_party_banned(world: &World, object_id: i32) -> bool {
    world.punishments.has_punishment(
        &object_id.to_string(),
        PunishmentAffect::Character,
        PunishmentType::PartyBan,
    )
}

/// Java `CharacterSelect`'s ban gate — the chosen char id / account / IP / HWID
/// under an active BAN. Checked before a banned character can enter the world.
pub(crate) fn is_banned(
    world: &World,
    char_id: i32,
    account: &str,
    ip: &str,
    hwid: Option<&str>,
) -> bool {
    world
        .punishments
        .player_has(PunishmentType::Ban, char_id, account, ip, hwid)
}

/// The HWID-ban / HWID-jail re-check when a client's fingerprint arrives after
/// enter-world (`RequestHardWareInfo` timing is client-driven). Kicks a
/// HWID-banned session and jails a HWID-jailed one.
pub(crate) fn on_hwid_received(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let hwid = world.hwids.get(&client_id).map(|h| h.mac_address.clone());
    let Some(hwid) = hwid else { return };
    if world
        .punishments
        .has_punishment(&hwid, PunishmentAffect::Hwid, PunishmentType::Ban)
    {
        crate::game_loop::helpers::disconnect_player(world, object_id);
        return;
    }
    if !world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.jailed)
        && world
            .punishments
            .has_punishment(&hwid, PunishmentAffect::Hwid, PunishmentType::Jail)
    {
        apply_jail_to_player(world, object_id, None);
    }
}

// ---------------------------------------------------------------------------
// Login re-apply + JailZone keep-in (Java `JailHandler.onPlayerLogin` /
// `JailZone.onExit`)
// ---------------------------------------------------------------------------

/// Whether any of a player's affect keys currently carries a JAIL punishment
/// (Java `Player.isJailed`). Needs the live account + IP, so it takes them
/// rather than reading them back off components.
fn is_jailed(world: &World, char_id: i32, account: &str, ip: &str, hwid: Option<&str>) -> bool {
    world
        .punishments
        .player_has(PunishmentType::Jail, char_id, account, ip, hwid)
}

/// Java `JailHandler.onPlayerLogin`: a jailed character logging in (or one
/// whose jail lifted while offline) is put in / taken out of the prison.
/// Called from the enter-world flow.
pub(crate) fn on_enter_world(world: &mut World, client_id: u32, object_id: i32) {
    let account = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.account.clone())
        .unwrap_or_default();
    let ip = world
        .clients
        .get(&client_id)
        .map(|cs| cs.addr().ip().to_string())
        .unwrap_or_default();
    let hwid = player_hwid(world, object_id);
    let jailed = is_jailed(world, object_id, &account, &ip, hwid.as_deref());
    let in_zone = in_jail_zone(world, object_id);
    let is_gm = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data));

    if jailed {
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.jailed = true;
        }
        if !in_zone {
            apply_jail_to_player(world, object_id, None);
        } else if let Some(expiration) = world
            .punishments
            .get(
                &object_id.to_string(),
                PunishmentAffect::Character,
                PunishmentType::Jail,
            )
            .map(|t| t.expiration)
        {
            // Already inside: only the time left (the character's own jail;
            // an account/IP/HWID one says nothing, as in Java).
            let left = expiration - commons::util::now_millis();
            let text = if left > 0 {
                format!(
                    "Jail time remaining: {}.",
                    commons::util::format_duration((left + 999) / 1000 * 1000)
                )
            } else {
                "You are jailed forever.".to_string()
            };
            crate::game_loop::helpers::send_text(world, object_id, &text);
        }
    } else if in_zone && !is_gm {
        remove_jail_from_player(world, object_id);
    }

    // Java `EnterWorld`: a chat-banned character logging in gets the chat-block
    // icon lit (its mask reads `is_chat_banned`).
    if is_chat_banned(world, object_id) {
        refresh_etc_status(world, object_id);
    }
    // …and 5.5 s later, if still banned, the `NO_CHAT` visual over the head.
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(CHAT_BAN_VISUAL_DELAY_MS),
        ScheduledTask::ChatBanVisual { object_id },
    );
}

/// `EnterWorld`'s chat-ban icon delay.
const CHAT_BAN_VISUAL_DELAY_MS: u64 = 5500;

/// `AbnormalVisualEffect.NO_CHAT`'s client id.
const NO_CHAT_VISUAL: i16 = 68;

/// `startAbnormalVisualEffect(NO_CHAT)` / `stopAbnormalVisualEffect(NO_CHAT)`.
pub(crate) fn set_no_chat_visual(world: &mut World, object_id: i32, on: bool) {
    use data::model::components::player::AdminVisuals;
    let mut visuals = world
        .objects
        .get_component::<AdminVisuals>(&object_id)
        .map_or_else(Vec::new, |v| v.0.clone());
    let had = visuals.contains(&NO_CHAT_VISUAL);
    if had == on {
        return;
    }
    visuals.retain(|&v| v != NO_CHAT_VISUAL);
    if on {
        visuals.push(NO_CHAT_VISUAL);
    }
    world
        .objects
        .add_components(&object_id, AdminVisuals(visuals));
    crate::game_loop::admin::flags::push_admin_visuals(world, object_id);
}

/// The `ChatBanVisual` task: `if (player.isChatBanned())
/// startAbnormalVisualEffect(NO_CHAT)`.
pub(crate) fn show_chat_ban_visual(world: &mut World, object_id: i32) {
    if world.objects.has_component::<Player>(&object_id) && is_chat_banned(world, object_id) {
        set_no_chat_visual(world, object_id, true);
    }
}

/// Whether the player is currently standing in a JailZone.
fn in_jail_zone(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::Position>(&object_id)
        .is_some_and(|pos| world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z))
}

/// JailZone keep-in (Java `JailZone.onExit`): a jailed player who has just
/// left the prison (`was_inside` is the zone state before this
/// revalidation) is told so at once and teleported back 2 s later
/// (`TeleportTask`, scattered). Java exempts nobody, a GM included. Called
/// from `revalidate_zone` after a position change.
pub(crate) fn enforce_jail_keep_in(world: &mut World, object_id: i32, was_inside: bool) {
    /// `ThreadPool.schedule(new TeleportTask(player, JAIL_IN_LOC), 2000)`.
    const RETURN_DELAY_MS: u64 = 2000;
    let jailed = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.jailed);
    if !jailed || !was_inside || in_jail_zone(world, object_id) {
        return;
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(RETURN_DELAY_MS),
        crate::game_loop::scheduler::ScheduledTask::JailReturn {
            player_oid: object_id,
        },
    );
    crate::game_loop::helpers::send_text(
        world,
        object_id,
        "You cannot cheat your way out of here. You must wait until your jail time is over.",
    );
}

/// `TeleportTask.run`: `if (_player.isOnline()) teleToLocation(JAIL_IN_LOC,
/// true)` — scattered, and whether or not the jail term has ended since.
pub(crate) fn handle_jail_return(world: &mut World, player_oid: i32) {
    if !world.objects.has_component::<Player>(&player_oid) {
        return;
    }
    crate::game_loop::death::teleport_player_scattered(
        world,
        player_oid,
        JAIL_IN_LOC.0,
        JAIL_IN_LOC.1,
        JAIL_IN_LOC.2,
    );
}

// ---------------------------------------------------------------------------
// Illegal player actions (Java `Util.handleIllegalPlayerAction` +
// `IllegalPlayerActionTask`, G35)
// ---------------------------------------------------------------------------

/// Who punishes an illegal action, in the punishment's row and the audit log.
const ILLEGAL_ACTION: &str = "IllegalPlayerActionTask";

/// [`handle_illegal_player_action`] at the configured severity
/// (`Config.DefaultPunish`) — what every packet-validation failure wants.
///
/// Reading the config here rather than at each call site removes the
/// `let punish = world.cfg.general.default_punish;` line that used to precede
/// all 35 of them. Reach for [`handle_illegal_player_action`] directly only to
/// pass a severity that isn't the configured default — as
/// `skills::handle_request_acquire_skill` does with
/// [`IllegalActionPunishment::None`].
pub(crate) fn illegal_action(world: &mut World, object_id: i32, message: &str) {
    let punishment = world.cfg.general.default_punish;
    handle_illegal_player_action(world, object_id, message, punishment);
}

/// Java `Util.handleIllegalPlayerAction`: warn the offender at once (and for
/// `KICKBAN`, drop their character + account access levels immediately), then
/// fire the audit/punish task 5 seconds later — Java's
/// `ThreadPool.schedule(new IllegalPlayerActionTask(...), 5000)`. The
/// constructor messages and the access-level drop happen at call time; the
/// audit record and the actual kick/ban/jail happen when the task runs.
pub(crate) fn handle_illegal_player_action(
    world: &mut World,
    object_id: i32,
    message: &str,
    punishment: IllegalActionPunishment,
) {
    let is_gm = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data));
    match punishment {
        IllegalActionPunishment::Kick => {
            crate::game_loop::helpers::send_text(
                world,
                object_id,
                "You will be kicked for illegal action, GM informed.",
            );
        }
        IllegalActionPunishment::KickBan => {
            if !is_gm {
                let account = world
                    .objects
                    .get_component_mut::<Player>(&object_id)
                    .map(|p| {
                        p.access_level = -1;
                        p.account.clone()
                    });
                world.char_access_levels.insert(object_id, -1);
                let _ = world.db.send(DbCommand::SetAccessLevel {
                    char_id: object_id,
                    level: -1,
                });
                let name = crate::game_loop::mail::char_name_by_id(world, object_id);
                record_access_level(PunishmentAffect::Character, &name, -1, ILLEGAL_ACTION);
                if let Some(account) = account {
                    record_access_level(PunishmentAffect::Account, &account, -1, ILLEGAL_ACTION);
                    let _ = world.login.link.send(
                        network::loginlink::LoginLinkCommand::SetAccountAccessLevel {
                            account,
                            level: -1,
                        },
                    );
                }
            }
            crate::game_loop::helpers::send_text(
                world,
                object_id,
                "You are banned for illegal action, GM informed.",
            );
        }
        IllegalActionPunishment::Jail => {
            crate::game_loop::helpers::send_text(world, object_id, "Illegal action performed!");
            crate::game_loop::helpers::send_text(
                world,
                object_id,
                "You will be teleported to GM Consultation Service area and jailed.",
            );
        }
        IllegalActionPunishment::None | IllegalActionPunishment::Broadcast => {}
    }
    let (char_name, account) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| (p.name.clone(), p.account.clone()))
        .unwrap_or_default();
    world.scheduler.schedule(
        world.tick + 5 * TICKS_PER_SECOND,
        ScheduledTask::IllegalActionPunish {
            object_id,
            message: message.to_string(),
            punishment,
            offender: Box::new((char_name, account, is_gm)),
        },
    );
}

/// The 5-second task body (Java `IllegalPlayerActionTask.run`): write the
/// audit record — always, GM or not — then apply the punishment to a non-GM.
/// The offender may have logged out during the delay; the ban/jail punishment
/// rows are keyed by character id and land regardless, the kick just no-ops.
/// Name, account and GM standing are the ones caught with the action (Java's
/// task holds the `Player`): the port re-read them, so a GM who logged out in
/// the five seconds was banned or jailed and the record lost the names.
pub(crate) fn on_illegal_action_punish(
    world: &mut World,
    object_id: i32,
    message: &str,
    punishment: IllegalActionPunishment,
    offender: &(String, String, bool),
) {
    let (char_name, account, is_gm) = offender;
    let is_gm = *is_gm;
    commons::audit::record(
        commons::audit::Category::Illegal,
        serde_json::json!({
            "char_name": char_name,
            "oid": object_id,
            "account": account,
            "message": message,
            "punishment": punishment.as_str(),
        }),
    );
    if is_gm {
        return;
    }
    let expiration =
        commons::util::now_millis() + world.cfg.general.default_punish_param.max(1) * 1000;
    match punishment {
        IllegalActionPunishment::None => {}
        IllegalActionPunishment::Broadcast => broadcast_message_to_gms(world, message),
        IllegalActionPunishment::Kick => {
            crate::game_loop::helpers::disconnect_player(world, object_id)
        }
        IllegalActionPunishment::KickBan => {
            start_punishment(
                world,
                object_id.to_string(),
                PunishmentAffect::Character,
                PunishmentType::Ban,
                expiration,
                message.to_string(),
                ILLEGAL_ACTION.to_string(),
            );
            crate::game_loop::helpers::disconnect_player(world, object_id);
        }
        IllegalActionPunishment::Jail => {
            start_punishment(
                world,
                object_id.to_string(),
                PunishmentAffect::Character,
                PunishmentType::Jail,
                expiration,
                message.to_string(),
                ILLEGAL_ACTION.to_string(),
            );
        }
    }
}

/// Send a plain-text system line to a player's client (Java `sendMessage`).
/// Java `AdminData.broadcastMessageToGMs`: a plain text line to every online
/// GM.
pub(crate) fn broadcast_message_to_gms(world: &World, message: &str) {
    let gms: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world
                .objects
                .get_component::<Player>(oid)
                .is_some_and(|p| p.is_gm(&world.data))
        })
        .collect();
    for gm in gms {
        crate::game_loop::helpers::send_text(world, gm, message);
    }
}

/// Redraw the chat-block icon (Java `sendPacket(new EtcStatusUpdate(this))`) —
/// its mask bit reads `is_chat_banned`, so a chat-ban change must resend it.
fn refresh_etc_status(world: &World, player_oid: i32) {
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, cid, player_oid);
    }
}
