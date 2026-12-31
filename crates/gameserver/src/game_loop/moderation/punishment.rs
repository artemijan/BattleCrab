use crate::game_loop::time::TICKS_PER_SECOND;
use std::fmt::Write as _;
use tracing::info;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::punishment::{
    IllegalActionPunishment, Punishment, PunishmentAffect, PunishmentType,
};
use db::DbCommand;

use crate::game_loop::helpers::{client_for_player, player, send_etc_status_update};

const JAIL_IN_LOC: (i32, i32, i32) = (-114_356, -249_645, -2984);
const JAIL_OUT_LOC: (i32, i32, i32) = (17836, 170_178, -3507);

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

pub(crate) fn on_expire(world: &mut World, punishment_id: i32) {
    let Some(task) = world.punishments.remove_by_id(punishment_id) else {
        return;
    };
    let _ = world.db.send(DbCommand::ExpirePunishment {
        id: task.id,
        at: commons::util::now_millis(),
    });
    set_ban_access_level(world, &task, 0);
    record_punishment(world, "punishment_expire", &task, "system");
    end_effect(world, &task);
}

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
            "punishment": task.ptype.into_str(),
            "affect": task.affect.into_str(),
            "target": target,
            "target_oid": char_id,
            "expires_at": (task.expiration > 0).then_some(task.expiration),
            "reason": task.reason,
        }),
    );
}

/// A negative access level is a ban, any other lifts it. `target` is an account
/// or a character name.
pub(crate) fn record_access_level(affect: PunishmentAffect, target: &str, level: i32, by: &str) {
    commons::audit::record(
        commons::audit::Category::GmAudit,
        serde_json::json!({
            "event": "access_level",
            "source": "game_server",
            "by": by,
            "affect": affect.into_str(),
            "target": target,
            "level": level,
        }),
    );
}

/// An account ban goes to the login server, a character ban to `accessLevel`.
/// The online character's level in memory must change too, or its next save
/// overwrites the ban.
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

/// `expiration` is unix millis, 0 for forever. `false` if that `(key, affect,
/// type)` is already punished.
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
        affect: affect.into_str().to_string(),
        ptype: ptype.into_str().to_string(),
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

pub(crate) fn stop_punishment(
    world: &mut World,
    key: &str,
    affect: PunishmentAffect,
    ptype: PunishmentType,
) -> bool {
    lift_punishment(world, key, affect, ptype, "system")
}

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

fn apply_effect(world: &mut World, task: &Punishment) {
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

fn end_effect(world: &mut World, task: &Punishment) {
    for oid in players_matching(world, task) {
        match task.ptype {
            PunishmentType::Jail => remove_jail_from_player(world, oid),
            PunishmentType::ChatBan => remove_chatban_from_player(world, oid),
            PunishmentType::Ban | PunishmentType::PartyBan => {}
        }
    }
}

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

#[cfg(test)]
pub(crate) fn unjail_character(world: &mut World, char_id: i32) -> bool {
    stop_punishment(
        world,
        &char_id.to_string(),
        PunishmentAffect::Character,
        PunishmentType::Jail,
    )
}

/// 0 minutes means forever (a 0 stamp).
pub(crate) fn expiration_from_minutes(minutes: i64) -> i64 {
    if minutes > 0 {
        commons::util::now_millis() + minutes * 60_000
    } else {
        0
    }
}

pub(crate) fn players_on_account(world: &World, account: &str) -> Vec<i32> {
    world
        .in_game_player_oids()
        .filter(|&oid| player(world, oid).is_some_and(|p| p.account == account))
        .collect()
}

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
                ClientSession::InGame(s) if s.conn.addr.ip().to_string() == task.key => {
                    Some(s.player_object_id())
                }
                _ => None,
            })
            .collect(),
        PunishmentAffect::Hwid => world
            .clients
            .values()
            .filter_map(|cs| match cs {
                ClientSession::InGame(s)
                    if world
                        .hwids
                        .get(&s.conn.client_id)
                        .is_some_and(|h| h.mac_address == task.key) =>
                {
                    Some(s.player_object_id())
                }
                _ => None,
            })
            .collect(),
    }
}

fn player_hwid(world: &World, object_id: i32) -> Option<String> {
    client_for_player(world, object_id)
        .and_then(|cid| world.hwids.get(&cid))
        .map(|h| h.mac_address.clone())
}

fn time_left(expiration: i64) -> Option<String> {
    let left = expiration - commons::util::now_millis();
    (left > 0).then(|| commons::util::format_duration((left + 999) / 1000 * 1000))
}

/// `task` is `None` for the login re-apply, which names no length.
fn apply_jail_to_player(world: &mut World, player_oid: i32, task: Option<&Punishment>) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.jailed = true;
    }
    crate::game_loop::space::instances::leave(world, player_oid);
    crate::game_loop::olympiad::matches::on_jailed(world, player_oid);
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
    let text = time_left(task.expiration).map_or_else(
        || "You've been jailed forever.".to_string(),
        |left| format!("You've been jailed for {left}!"),
    );
    crate::game_loop::helpers::send_text(world, player_oid, &text);
}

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

pub(crate) fn run_jail_teleport(world: &mut World, object_id: i32, into_jail: bool) {
    if client_for_player(world, object_id).is_none() {
        return;
    }
    let (x, y, z) = if into_jail { JAIL_IN_LOC } else { JAIL_OUT_LOC };
    crate::game_loop::death::teleport_player_scattered(world, object_id, x, y, z);
}

/// One second is added to the time left, so a ban never reads "0 minutes".
fn apply_chatban_to_player(world: &mut World, player_oid: i32, expiration: i64) {
    let delay = (expiration - commons::util::now_millis()) / 1000 + 1;
    if delay > 0 {
        let hours = delay / 3600;
        let minutes = (delay % 3600) / 60;
        let mut message = "You've been chat banned for ".to_string();
        if hours > 0 {
            let _ = write!(message, "{hours} hour{}", if hours > 1 { "s" } else { "" });
            message.push_str(if minutes > 0 { " and " } else { "." });
        }
        if minutes > 0 || hours == 0 {
            let _ = write!(
                message,
                "{minutes} minute{}.",
                if minutes > 1 { "s" } else { "" }
            );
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
    send_etc_status_update(world, player_oid);
}

fn remove_chatban_from_player(world: &mut World, player_oid: i32) {
    set_no_chat_visual(world, player_oid, false);
    crate::game_loop::helpers::send_sm_bare_to_player(
        world,
        player_oid,
        network::server_packets::sm_ids::CHAT_ENABLED,
    );
    send_etc_status_update(world, player_oid);
}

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

pub(crate) fn is_chat_banned(world: &World, object_id: i32) -> bool {
    let account = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or_default(|p| p.account.clone());
    world.punishments.player_has(
        PunishmentType::ChatBan,
        object_id,
        &account,
        &crate::game_loop::helpers::player_ip(world, object_id).unwrap_or_default(),
        player_hwid(world, object_id).as_deref(),
    )
}

/// Only the character affect counts, unlike the other bans.
pub(crate) fn is_party_banned(world: &World, object_id: i32) -> bool {
    world.punishments.has_punishment(
        &object_id.to_string(),
        PunishmentAffect::Character,
        PunishmentType::PartyBan,
    )
}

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

pub(crate) fn on_enter_world(world: &mut World, client_id: u32, object_id: i32) {
    let account = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or_default(|p| p.account.clone());
    let ip = world
        .clients
        .get(&client_id)
        .map_or_default(|cs| cs.addr().ip().to_string());
    let hwid = player_hwid(world, object_id);
    let jailed = world.punishments.player_has(
        PunishmentType::Jail,
        object_id,
        &account,
        &ip,
        hwid.as_deref(),
    );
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
            let text = time_left(expiration).map_or_else(
                || "You are jailed forever.".to_string(),
                |left| format!("Jail time remaining: {left}."),
            );
            crate::game_loop::helpers::send_text(world, object_id, &text);
        }
    } else if in_zone && !is_gm {
        remove_jail_from_player(world, object_id);
    }

    if is_chat_banned(world, object_id) {
        send_etc_status_update(world, object_id);
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(CHAT_BAN_VISUAL_DELAY_MS),
        ScheduledTask::ChatBanVisual { object_id },
    );
}

const CHAT_BAN_VISUAL_DELAY_MS: u64 = 5500;

const NO_CHAT_VISUAL: i16 = 68;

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

pub(crate) fn show_chat_ban_visual(world: &mut World, object_id: i32) {
    if world.objects.has_component::<Player>(&object_id) && is_chat_banned(world, object_id) {
        set_no_chat_visual(world, object_id, true);
    }
}

fn in_jail_zone(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::Position>(&object_id)
        .is_some_and(|pos| world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z))
}

/// `was_inside` is the zone state before this revalidation.
pub(crate) fn enforce_jail_keep_in(world: &mut World, object_id: i32, was_inside: bool) {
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

const ILLEGAL_ACTION: &str = "IllegalPlayerActionTask";

pub(crate) fn illegal_action(world: &mut World, object_id: i32, message: &str) {
    let punishment = world.cfg.general.default_punish;
    handle_illegal_player_action(world, object_id, message, punishment);
}

/// `(character, account)`, both empty once the player has left the world.
pub(crate) fn name_and_account(world: &World, object_id: i32) -> (String, String) {
    player(world, object_id).map_or_default(|p| (p.name.clone(), p.account.clone()))
}

/// The warning and the `KICKBAN` access-level drop happen now; the audit record
/// and the punishment 5 s later.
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
    let (char_name, account) = name_and_account(world, object_id);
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

/// Name, account and GM standing must be the ones captured with the action: the
/// offender may have logged out since.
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
            "punishment": punishment.into_str(),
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
            crate::game_loop::helpers::disconnect_player(world, object_id);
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

pub(crate) fn broadcast_message_to_gms(world: &World, message: &str) {
    let gms: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| world.comp_is::<Player>(*oid, |p| p.is_gm(&world.data)))
        .collect();
    for gm in gms {
        crate::game_loop::helpers::send_text(world, gm, message);
    }
}
