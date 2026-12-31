use super::henna_rows;
use super::item_reuses_to_save;
use super::packets_handled;
use super::reuses_to_save;
use super::store_and_remove_player;
use crate::game_loop::character::inventory;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::session::ClientSession;
use crate::game_loop::session::InGame;
use crate::game_loop::session::Session;
use crate::game_loop::world::World;
use network::NetEvent;
use network::loginlink::LoginLinkCommand;
use network::loginlink::LoginLinkEvent;
use network::loginlink::SessionKey;
use network::server_packets;
use std::collections::HashMap;
use tracing::debug;
use tracing::error;
use tracing::info;
use tracing::warn;
pub(crate) fn handle_net_event(world: &mut World, event: NetEvent) {
    match event {
        NetEvent::Connected {
            client_id,
            out,
            addr,
        } => {
            world.clients.insert(
                client_id,
                ClientSession::Connecting(Session::new(client_id, out, addr)),
            );
            super::auth_guard::arm(world, client_id);
            debug!(
                "GameLoop: client {client_id} connected from {addr} ({} online).",
                world.clients.len()
            );
        }
        // `_permit` is held to the end of this arm, so the packet stays in
        // flight until fully handled.
        NetEvent::Received {
            client_id,
            data,
            permit: _permit,
        } => {
            // A handler that panics may die mid-mutation, so only that client
            // is disconnected and the game thread runs on.
            let opcode = data.first().copied();
            packets_handled().incr();
            let span = tracing::info_span!(
                "packet",
                client_id,
                oid = world.player_oid(client_id),
                opcode = opcode
            );
            let _entered = span.enter();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                on_packet(world, client_id, &data);
            }))
            .is_err()
            {
                error!(
                    "GameLoop: panic while handling packet {:#04x?} from client {client_id}; disconnecting that client.",
                    opcode.unwrap_or(0)
                );
                disconnect_or_drop(world, client_id);
            }
        }
        NetEvent::ProtocolVersion { client_id, version } => {
            world.protocol_versions.insert(client_id, version);
        }
        NetEvent::Disconnected { client_id } => {
            disconnect_or_drop(world, client_id);
        }
    }
}

fn disconnect_or_drop(world: &mut World, client_id: u32) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_disconnect(world, client_id);
    }))
    .is_err()
    {
        error!(
            "GameLoop: panic in the disconnect path for client {client_id}; dropping the session unsaved."
        );
        world.clients.remove(&client_id);
    }
}

pub(crate) fn can_logout(world: &World, object_id: i32) -> bool {
    if crate::game_loop::helpers::has_item_request(world, object_id) {
        return false;
    }
    if crate::game_loop::combat::has_attack_stance(world, object_id)
        && !(world.cfg.general.gm_restart_fighting
            && crate::game_loop::helpers::is_gm(world, object_id))
    {
        return false;
    }
    !world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(data::model::Player::is_registered_on_event)
}

/// `None` when the player has a store open and stays behind as an unattended
/// shop.
fn take_session_unless_shop(
    world: &mut World,
    client_id: u32,
    event: &str,
) -> Option<Session<InGame>> {
    if crate::game_loop::commerce::offline_trade::enter_offline_mode(world, client_id) {
        return None;
    }
    record_accounting(world, client_id, event, None);
    let Some(ClientSession::InGame(session)) = world.clients.remove(&client_id) else {
        unreachable!("the caller checked that the client is in the game");
    };
    Some(session)
}

pub(crate) fn handle_request_restart(world: &mut World, client_id: u32) {
    let Some(ClientSession::InGame(s)) = world.clients.get(&client_id) else {
        return;
    };
    if !can_logout(world, s.player_object_id()) {
        s.send(server_packets::restart_response(false));
        s.send(server_packets::action_failed());
        return;
    }
    let Some(s) = take_session_unless_shop(world, client_id, "restart") else {
        return;
    };
    store_and_remove_player(world, s.player_object_id());
    info!(
        "GameLoop: '{}' logged out to character selection.",
        s.account()
    );

    // The list reload must be queued after the player's save on the DB channel.
    let s = s.into_authenticated();
    s.send(server_packets::restart_response(true));
    let account = s.account().to_string();
    world
        .clients
        .insert(client_id, ClientSession::Authenticated(s));
    let _ = world
        .db
        .send(db::DbCommand::LoadCharacters { client_id, account });
}

pub(crate) fn handle_logout(world: &mut World, client_id: u32) {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            if !can_logout(world, s.player_object_id()) {
                s.send(server_packets::action_failed());
                return;
            }
            let Some(s) = take_session_unless_shop(world, client_id, "logout") else {
                return;
            };
            crate::game_loop::events::tvt::on_player_logout(world, s.player_object_id());
            store_and_remove_player(world, s.player_object_id());
            info!("GameLoop: '{}' logged out.", s.account());
            s.send(server_packets::leave_world());
        }
        Some(ClientSession::Authenticated(_) | ClientSession::InLobby(_)) => {
            world.clients.remove(&client_id);
        }
        Some(_) | None => {}
    }
}

pub(crate) fn on_disconnect(world: &mut World, client_id: u32) {
    drop_session(world, client_id, true);
}

/// `may_linger`: a player who may not log out stays in the world for
/// `COMBAT_TIME`; a kick removes at once.
fn drop_session(world: &mut World, client_id: u32, may_linger: bool) {
    // Drain before the session is torn down: afterwards the inventory is gone.
    inventory::drain_item_audit(world);

    record_accounting(world, client_id, "disconnect", None);

    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            let oid = s.player_object_id();
            let trader = crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid);
            if !trader && (!may_linger || can_logout(world, oid)) {
                crate::game_loop::events::tvt::on_player_logout(world, oid);
                store_and_remove_player(world, oid);
            } else if !trader {
                world.scheduler.schedule(
                    world.tick + crate::game_loop::combat::COMBAT_STANCE_TICKS,
                    crate::game_loop::scheduler::ScheduledTask::DisconnectedLogout {
                        player_object_id: oid,
                    },
                );
            }
        }
        Some(ClientSession::Entering(s)) => {
            // The save must carry every child collection: `store_player`
            // reconciles them, so empty lists would wipe the character.
            let b = s.player();
            let _ = world.db.send(db::DbCommand::StorePlayer {
                save: Box::new(db::PlayerSaveData {
                    store_items: true,
                    base: db::PlayerSnapshot {
                        online: 0,
                        ..db::PlayerSnapshot::of(
                            &b.player,
                            &b.position,
                            &b.vitals,
                            &b.player_vitals,
                        )
                    },
                    pets: b.pets.0.values().cloned().collect(),
                    summons: b.summons.0.clone(),
                    summon_effects: b.summon_effects.0.clone(),
                    items: b
                        .inventory
                        .to_rows()
                        .into_iter()
                        .chain(b.warehouse.to_rows())
                        .chain(b.freight.to_rows())
                        .chain(b.pet_inventory.to_rows())
                        .collect(),
                    skills: b
                        .skills
                        .0
                        .iter()
                        .map(|(id, lvl)| {
                            (*id, *lvl, b.skill_enchants.0.get(id).copied().unwrap_or(0))
                        })
                        .collect(),
                    skills_by_index: HashMap::default(),
                    hennas_by_index: HashMap::default(),
                    shortcuts_by_index: HashMap::default(),
                    class_index: b.player.class_index,
                    subclasses: b.player.live_subclasses(),
                    hennas: henna_rows(&b.henna),
                    recipe_book: b
                        .recipe_book
                        .dwarven
                        .iter()
                        .map(|&id| (id, true))
                        .chain(b.recipe_book.common.iter().map(|&id| (id, false)))
                        .collect(),
                    variables: b
                        .variables
                        .0
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    shortcuts: b.shortcuts.0.values().copied().collect(),
                    macros: b.macros.entries.clone(),
                    bookmarks: b.player.bookmarks.values().cloned().collect(),
                    quests: b.quests.0.clone(),
                    skill_reuses: reuses_to_save(world, Some(&b.reuses)),
                    // The buffs were never applied, so write the loaded rows
                    // back: `buffs_to_save` would read empty `Buffs` and drop
                    // them all.
                    skill_buffs: b.pending_buffs.clone(),
                    item_reuses: item_reuses_to_save(world, Some(&b.item_reuses)),
                }),
            });
        }
        _ => {}
    }
    world.clients.remove(&client_id);
    world.protocol_versions.remove(&client_id);
    release_account(world, client_id);
    debug!(
        "GameLoop: client {client_id} disconnected ({} online).",
        world.clients.len()
    );
}

pub(crate) fn release_account(world: &mut World, client_id: u32) {
    world.hwids.remove(&client_id);
    world.client_tracerts.remove(&client_id);
    world.secondary_auth.remove(&client_id);
    world.secondary_auth_waiting.remove(&client_id);
    let account = world
        .login
        .accounts_in_gameserver
        .iter()
        .find(|(_, id)| **id == client_id)
        .map(|(a, _)| a.clone());
    if let Some(account) = account {
        world.login.accounts_in_gameserver.remove(&account);
        world.login.waiting.remove(&account);
        let _ = world
            .login
            .link
            .send(LoginLinkCommand::PlayerLogout { account });
    }
}

pub(crate) fn finish_disconnected_logout(world: &mut World, oid: i32) {
    if world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_none()
        || world.clients.client_of_player(oid).is_some()
        || crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid)
    {
        return;
    }
    crate::game_loop::events::tvt::on_player_logout(world, oid);
    store_and_remove_player(world, oid);
}

pub(crate) fn handle_login_link_event(world: &mut World, event: LoginLinkEvent) {
    match event {
        LoginLinkEvent::Registered {
            server_id,
            server_name,
        } => {
            info!("GameLoop: registered as Server {server_id}: {server_name}.");
            world.login.server_id = Some(server_id);
            world.login.server_name = Some(server_name);
            // A restarted login server has forgotten who is in game; without
            // this list a second login would go unkicked.
            let mut accounts: Vec<String> = world
                .clients
                .iter()
                .filter_map(|(_, cs)| match cs {
                    ClientSession::InGame(s) => Some(s.account().to_string()),
                    _ => None,
                })
                .collect();
            if !accounts.is_empty() {
                accounts.sort_unstable();
                let _ = world
                    .login
                    .link
                    .send(LoginLinkCommand::PlayerInGame { accounts });
            }
        }
        LoginLinkEvent::PlayerAuthResponse {
            account,
            key,
            authed,
        } => handle_player_auth_response(world, account, key, authed),
        LoginLinkEvent::KickPlayer { account } => handle_kick(world, account),
        LoginLinkEvent::RequestCharacters { account } => {
            let _ = world.db.send(db::DbCommand::CountCharacters { account });
        }
        LoginLinkEvent::ChangePasswordResponse { character, message } => {
            if let Some((client_id, _)) =
                crate::game_loop::party::find_player_by_name(world, &character)
            {
                crate::game_loop::helpers::send_message(world, client_id, &message);
            }
        }
        LoginLinkEvent::Failed { reason } => {
            warn!("GameLoop: login-server registration failed (reason {reason}).");
        }
    }
}

/// Five addresses: the client's own first, then the four hops before it.
pub(crate) fn send_client_tracert(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(ClientSession::Entering(s)) = world.clients.get(&client_id) else {
        return;
    };
    let Some(bytes) = body.get(..20) else {
        return;
    };
    let mut trace = [[0u8; 4]; 5];
    for (i, hop) in trace.iter_mut().enumerate() {
        hop.copy_from_slice(&bytes[i * 4..i * 4 + 4]);
    }
    let address = |i: usize| {
        let b = &bytes[i * 4..i * 4 + 4];
        format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
    };
    let _ = world.login.link.send(LoginLinkCommand::PlayerTracert {
        account: s.account().to_string(),
        pc_ip: address(0),
        hops: [address(1), address(2), address(3), address(4)],
    });
    world.client_tracerts.insert(client_id, trace);
}

/// The answer must also match the key this client sent, as another client may
/// have taken the name meanwhile. An older login server sends no key.
pub(crate) fn handle_player_auth_response(
    world: &mut World,
    account: String,
    key: Option<SessionKey>,
    authed: bool,
) {
    let Some(waiting) = world.login.waiting.get(&account) else {
        return;
    };
    if key.is_some_and(|key| key != waiting.session_key) {
        debug!("GameLoop: late login answer for account {account}, about another session.");
        return;
    }
    let Some(waiting) = world.login.waiting.remove(&account) else {
        return;
    };
    let client_id = waiting.client_id;
    if authed {
        let _ = world.login.link.send(LoginLinkCommand::PlayerInGame {
            accounts: vec![account.clone()],
        });
        if let Some(ClientSession::Connecting(s)) = world.clients.remove(&client_id) {
            let s = s.into_authenticated(account.clone(), waiting.session_key);
            s.send(server_packets::login_success());
            info!(
                "GameLoop: client {} authenticated as '{}'.",
                s.conn.client_id,
                s.account()
            );
            world
                .clients
                .insert(client_id, ClientSession::Authenticated(s));
            // Asked ahead of the character list, so the answer arrives before
            // the lobby exists.
            crate::game_loop::client::secondary_auth::load_for(world, client_id, &account);
            let _ = world
                .db
                .send(db::DbCommand::LoadCharacters { client_id, account });
        }
    } else {
        warn!("GameLoop: session key incorrect, closing connection for account {account}.");
        send_to_client(world, client_id, server_packets::login_fail(0, 1)); // 1 = system error, log in later.
        world.login.accounts_in_gameserver.remove(&account);
        world.clients.remove(&client_id);
        let _ = world
            .login
            .link
            .send(LoginLinkCommand::PlayerLogout { account });
    }
}

pub(crate) fn on_characters_loaded(
    world: &mut World,
    client_id: u32,
    account: &str,
    chars: Vec<data::model::char_data::CharData>,
    send_list: bool,
) {
    for c in &chars {
        crate::game_loop::mail::on_character_created(world, &c.name, c.object_id);
    }
    let ids: Vec<i32> = chars.iter().map(|c| c.object_id).collect();
    crate::game_loop::commerce::offline_trade::on_character_list(world, &ids);
    let mut s = match world.clients.remove(&client_id) {
        Some(ClientSession::Authenticated(s)) => s.into_lobby(chars),
        Some(ClientSession::InLobby(mut s)) => {
            s.set_chars(chars);
            s
        }
        other => {
            if let Some(cs) = other {
                world.clients.insert(client_id, cs);
            }
            return;
        }
    };
    let active_id = std::mem::replace(&mut s.state.next_active_id, -1);
    if send_list {
        let body = server_packets::char_selection_info(
            account,
            s.play_ok1(),
            &s.state.chars,
            active_id,
            &server_packets::CharSelectCtx {
                max_characters: world.max_characters_per_account,
                exp: &world.data.experience,
                olympiad: &world.olympiad,
                rate_vitality_exp_multiplier: world.cfg.rates.rate_vitality_exp_multiplier,
                balthus_knights: crate::game_loop::admin::premium::may_start_balthus_knight(
                    world, account,
                ),
            },
        );
        s.send(body);
    }
    world.clients.insert(client_id, ClientSession::InLobby(s));
}

pub(crate) fn record_accounting(
    world: &World,
    client_id: u32,
    event: &str,
    char_name: Option<&str>,
) {
    let session = world.clients.get(&client_id);
    let account = session.and_then(|s| s.account()).map(str::to_string);
    let char_name = char_name.map(str::to_string).or_else(|| match session {
        Some(ClientSession::InGame(s)) => world
            .objects
            .get_component::<data::model::Player>(&s.player_object_id())
            .map(|p| p.name.clone()),
        _ => None,
    });
    commons::audit::record(
        commons::audit::Category::Accounting,
        serde_json::json!({
            "event": event,
            "account": account,
            "char_name": char_name,
            "client_id": client_id,
        }),
    );
}

/// The character must be saved and removed before the new client can load it,
/// or the new login reads a stale save.
pub(crate) fn handle_kick(world: &mut World, account: String) {
    if let Some(&client_id) = world.login.accounts_in_gameserver.get(&account) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_ARE_LOGGED_IN_TO_TWO_PLACES_IF_YOU_SUSPECT_ACCOUNT_THEFT_WE_RECOMMEND_CHANGING_YOUR_PASSWORD_SCANNING_YOUR_COMPUTER_FOR_VIRUSES_AND_USING_AN_ANTI_VIRUS_SOFTWARE,
        );
        info!("GameLoop: '{account}' kicked by login (second login).");
        record_accounting(world, client_id, "kicked_by_login", None);
        drop_session(world, client_id, false);
        return;
    }
    // A client of this account still waiting on its `PlayerAuthResponse` must
    // be left waiting, not removed.
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::PlayerLogout { account });
}
