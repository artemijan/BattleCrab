//! The session lifecycle: network events (connect/receive/disconnect),
//! restart/logout, the login-link handshake, character-list load and kick.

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
/// One network event: connect, inbound packet (dispatched under the
/// per-packet panic guard), or disconnect.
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
        // `_permit` is the connection's in-flight slot: holding it to the end
        // of this arm keeps the packet "in flight" until it is fully handled.
        NetEvent::Received {
            client_id,
            data,
            permit: _permit,
        } => {
            // Java `ExecuteThread`/`PacketHandler` catches Throwable around
            // each packet's run(), so one bad packet (an admin command with
            // missing args, a malformed bypass…) must not take the whole
            // game thread down. `World` is a single-thread structure with
            // no lock poisoning to worry about, but the handler may have
            // died mid-mutation, so the offending client's session state is
            // suspect: disconnect them (persist + clean removal) so they
            // come back clean while everyone else plays on.
            let opcode = data.first().copied();
            packets_handled().incr();
            // Correlation span: every log line emitted while handling this
            // packet inherits these fields, which turns "what happened to
            // this player" into one query over the JSON log instead of a
            // manual reconstruction from interleaved lines.
            //
            // Deliberately allocation-free. This is the game thread and the
            // span is built per packet, so the fields are `i32`s only — a
            // `char_name` here would mean a `String` clone per packet. The
            // name lives on the audit records, which carry it already, and
            // `oid` is the join key between the two.
            let span = tracing::info_span!(
                "packet",
                client_id,
                oid = world.player_oid(client_id),
                opcode = opcode
            );
            let _entered = span.enter();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                on_packet(world, client_id, data);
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

/// [`on_disconnect`], and if the save path itself panics, drop the raw session
/// instead (closes the socket, skips the store) so it does not linger.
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

/// Port of `Player.canLogout`: refuse a restart/logout while an item window
/// is open, while fighting (`AttackStanceTaskManager.hasAttackStanceTask`),
/// or while signed up for an event. Java's subclass-change lock has no
/// counterpart: a class change runs to its end inside one packet here.
///
/// `GMRestartFighting` (**True** here, and Java's own default) is the exemption:
/// `!(isGM() && Config.GM_RESTART_FIGHTING)`, the access level like every other
/// member of the GM-restriction family.
pub(crate) fn can_logout(world: &World, object_id: i32) -> bool {
    // An item window is open.
    if crate::game_loop::helpers::has_item_request(world, object_id) {
        return false;
    }
    if crate::game_loop::combat::has_attack_stance(world, object_id)
        && !(world.cfg.general.gm_restart_fighting
            && crate::game_loop::helpers::is_gm(world, object_id))
    {
        return false;
    }
    // `isRegisteredOnEvent()`: signed up for an event or already in it.
    !world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(data::model::Player::is_registered_on_event)
}

/// The session of an in-game client whose player leaves the world, taken out of
/// the table with `event` in the accounting log. Java: `if
/// (!enteredOfflineMode(player)) { storeMe().deleteMe(); }`: a player with a
/// store open stays behind as an unattended shop, and the result is `None`.
fn take_session_unless_shop(
    world: &mut World,
    client_id: u32,
    event: &str,
) -> Option<Session<InGame>> {
    if crate::game_loop::commerce::offline_trade::enter_offline_mode(world, client_id) {
        return None;
    }
    // `Disconnection.deleteMe`: "Logged out, " + player.
    record_accounting(world, client_id, event, None);
    let Some(ClientSession::InGame(session)) = world.clients.remove(&client_id) else {
        unreachable!("the caller checked that the client is in the game");
    };
    Some(session)
}

/// Port of `clientpackets/RequestRestart.runImpl`: save + leave the world, drop
/// the session back to the character-selection lifecycle, and re-send the
/// character list. Olympiad/instance handling doesn't apply yet.
pub(crate) fn handle_request_restart(world: &mut World, client_id: u32) {
    let Some(ClientSession::InGame(s)) = world.clients.get(&client_id) else {
        return; // Java gates by IN_GAME
    };
    // `!canLogout()` → RestartResponse.FALSE + ActionFailed, keep the player in.
    if !can_logout(world, s.player_object_id()) {
        s.send(server_packets::restart_response(false));
        s.send(server_packets::action_failed());
        return;
    }
    // Java still writes RestartResponse/CharSelectionInfo to the now-closed
    // client of an unattended shop; the port simply stops here, which is the
    // same observable outcome.
    let Some(s) = take_session_unless_shop(world, client_id, "restart") else {
        return;
    };
    store_and_remove_player(world, s.player_object_id());
    info!(
        "GameLoop: '{}' logged out to character selection.",
        s.account()
    );

    // Java: setConnectionState(AUTHENTICATED) + RestartResponse.TRUE, then a
    // freshly restored CharSelectionInfo. The reload arrives through the normal
    // Authenticated → InLobby path (`on_characters_loaded`, send_list=true) and
    // is ordered after the StorePlayer above on the DB channel.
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

/// Port of `clientpackets/Logout.runImpl`: save + leave the world, acknowledge
/// with `LeaveWorld`, and close. Valid from the lobby too (Java gates by
/// AUTHENTICATED + `IN_GAME`), where it just disconnects. In-game, `canLogout`
/// gates it the same way as `handle_request_restart`.
pub(crate) fn handle_logout(world: &mut World, client_id: u32) {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            // `!canLogout()` → just ActionFailed, no LeaveWorld, stay in-game.
            if !can_logout(world, s.player_object_id()) {
                s.send(server_packets::action_failed());
                return;
            }
            // The session is gone by the time the socket closes, so the
            // `disconnect` record that follows names nobody.
            let Some(s) = take_session_unless_shop(world, client_id, "logout") else {
                return;
            };
            // TvT: drop a logging-out participant + forfeit if a team emptied
            // (Java's `onPlayerLogout` listener). No-op off-event.
            crate::game_loop::events::tvt::on_player_logout(world, s.player_object_id());
            store_and_remove_player(world, s.player_object_id());
            info!("GameLoop: '{}' logged out.", s.account());
            // Dropping the session closes the socket after the queued packet
            // is flushed; the resulting `Disconnected` event runs the login
            // notify in `on_disconnect`.
            s.send(server_packets::leave_world());
        }
        // No player: Java `client.disconnect()`. `Logout` is valid in
        // `AUTHENTICATED` and `IN_GAME` only; before authentication and while
        // entering (the character already loaded and marked online) Java does
        // not handle it.
        Some(ClientSession::Authenticated(_) | ClientSession::InLobby(_)) => {
            world.clients.remove(&client_id);
        }
        Some(_) | None => {}
    }
}

/// Clean up a disconnected client and inform the login server (Java
/// `GameClient.onDisconnection`).
pub(crate) fn on_disconnect(world: &mut World, client_id: u32) {
    drop_session(world, client_id, true);
}

/// The disconnect cleanup. `may_linger` is Java's `onDisconnection` path, where
/// a player who may not log out stays for `COMBAT_TIME`; a kick is
/// `storeAndDeleteWith`, which stores and removes at once.
fn drop_session(world: &mut World, client_id: u32, may_linger: bool) {
    // Flush any item losses this player noted before the session is torn down —
    // after removal the inventory is gone and the per-tick drain would never
    // see them. The last thing someone does before vanishing is exactly what an
    // audit gets asked about.
    inventory::drain_item_audit(world);

    // Java `GameClient.onDisconnection` → the `accounting` logger. Recorded
    // first, while the account and character are still reachable through the
    // session.
    record_accounting(world, client_id, "disconnect", None);

    // Unexpected disconnect while a character is loaded: persist it (Java
    // `GameClient.onDisconnection` → `Disconnection.storeMe().deleteMe()`).
    // In `Entering` the Player is still held by the session, not the world.
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            let oid = s.player_object_id();
            // Java `GameClient.onDisconnection`: the account logout is sent
            // either way, but a player already in offline mode is *not*
            // deleted. The session is gone before the socket event in the
            // port's own offline path, so this only guards a redundant event.
            let trader = crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid);
            if !trader && (!may_linger || can_logout(world, oid)) {
                // TvT: same participant-drop / forfeit on an unexpected disconnect.
                crate::game_loop::events::tvt::on_player_logout(world, oid);
                store_and_remove_player(world, oid);
            } else if !trader {
                // `Disconnection.onDisconnection`: one who may not log out —
                // fighting, above all — stays in the world, without a client,
                // for `COMBAT_TIME` before the store and removal.
                world.scheduler.schedule(
                    world.tick + crate::game_loop::combat::COMBAT_STANCE_TICKS,
                    crate::game_loop::scheduler::ScheduledTask::DisconnectedLogout {
                        player_object_id: oid,
                    },
                );
            }
        }
        Some(ClientSession::Entering(s)) => {
            // The Player is still held by the session, not the world store, so
            // build the full save straight from the loaded `PlayerData`. It must
            // carry every child collection: `store_player` reconciles them, so an
            // items/skills-empty save here would wipe the just-loaded character.
            let b = s.player();
            let _ = world.db.send(db::DbCommand::StorePlayer {
                save: Box::new(db::PlayerSaveData {
                    // Unconditional here, unlike the periodic save: this is the
                    // logout/disconnect store, which is Java's `storeMe()` path
                    // rather than `autoSave()`, and the comment above says why
                    // an items-empty save would be destructive.
                    store_items: true,
                    base: db::PlayerSnapshot {
                        // `deleteMe` → `setOnlineStatus(false, true)`.
                        online: 0,
                        ..db::PlayerSnapshot::of(
                            &b.player,
                            &b.position,
                            &b.vitals,
                            &b.player_vitals,
                        )
                    },
                    // No summon can exist before entering the world, so the
                    // rows loaded at login are still current — but they must be
                    // written back, since `store_player` reconciles.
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
                    // This character never spawned, so its buffs were never
                    // applied — they're still the untouched rows the select path
                    // loaded. Write them straight back: running them through
                    // `buffs_to_save` (which reads the empty live `Buffs`
                    // component) would silently drop every buff of anyone who
                    // disconnects between char-select and enter-world.
                    skill_buffs: b.pending_buffs.clone(),
                    item_reuses: item_reuses_to_save(world, Some(&b.item_reuses)),
                }),
            });
        }
        _ => {}
    }
    world.clients.remove(&client_id);
    world.protocol_versions.remove(&client_id); // the connection's, not the character's
    release_account(world, client_id);
    debug!(
        "GameLoop: client {client_id} disconnected ({} online).",
        world.clients.len()
    );
}

/// What a connection leaves behind when it closes, whether or not the body
/// stays in the world: its hardware and PIN state, and the account's hold on
/// this server.
pub(crate) fn release_account(world: &mut World, client_id: u32) {
    world.hwids.remove(&client_id); // Java `GameClient` hardware info dies with the connection (G31).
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

/// The `DisconnectedLogout` task: Java's delayed `if (_player.isOnline())
/// storeAndDelete()`. Nothing to do when the character already left (a new
/// login took it over through `CharacterSelect`, or it was stored some other
/// way) or a session drives it again.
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

/// One login-link event: registration, auth response, kick, char-count ask.
pub(crate) fn handle_login_link_event(world: &mut World, event: LoginLinkEvent) {
    match event {
        LoginLinkEvent::Registered {
            server_id,
            server_name,
        } => {
            info!("GameLoop: registered as Server {server_id}: {server_name}.");
            world.login.server_id = Some(server_id);
            world.login.server_name = Some(server_name);
            // "Send list of currently online players": a login server that
            // restarted (or a link that dropped) has forgotten who is in game
            // here, and without this would let a second login onto an account
            // that is playing go through unkicked. Unattended shops are not
            // sent (`!player.isInOfflineMode()`); they hold no session.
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
            // Ask the DB thread; reply on the CharCount event.
            let _ = world.db.send(db::DbCommand::CountCharacters { account });
        }
        // `ChangePasswordResponse`: `World.getPlayer(character)` gets the
        // line, if online.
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

/// `EnterWorld.readImpl`'s five 4-byte addresses, then
/// `LoginServerThread.sendClientTracert` and `client.setClientTracert`: the
/// first is the client's own, the other four the hops before it. Only for a
/// client entering the world (Java returns before it for a client with no
/// player); a body too short to hold them sends and keeps nothing.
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

/// Port of the `PlayerAuthResponse` (0x03) branch of `LoginServerThread.run`.
///
/// Java takes the answer for whoever waits under that account name. A client
/// can leave and another come in its place before the answer arrives, so it
/// must also be about the key this client sent; a deliberate difference. The
/// client's own answer is then still on its way. An older login server sends no
/// `key`, and its answers go by the name.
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
            // `setAccountName`'s `SecondaryPasswordAuth` (with
            // `SecondaryAuth.xml` on), asked ahead of the character list so
            // the DB thread answers it before the lobby exists.
            crate::game_loop::client::secondary_auth::load_for(world, client_id, &account);
            // Load the character list; CharSelectionInfo is sent on the result.
            let _ = world
                .db
                .send(db::DbCommand::LoadCharacters { client_id, account });
        }
    } else {
        warn!("GameLoop: session key incorrect, closing connection for account {account}.");
        send_to_client(world, client_id, server_packets::login_fail(0, 1)); // SYSTEM_ERROR_LOGIN_LATER
        world.login.accounts_in_gameserver.remove(&account);
        world.clients.remove(&client_id); // disconnect after the queued packet
        let _ = world
            .login
            .link
            .send(LoginLinkCommand::PlayerLogout { account });
    }
}

/// A character list came back from the DB. Always cache it on the session (for
/// slot → object-id mapping); send `CharSelectionInfo` only when `send_list`
/// (login/delete/restore) — after creation Java caches without re-sending.
/// Transitions `Authenticated` → `InLobby` on the first load.
pub(crate) fn on_characters_loaded(
    world: &mut World,
    client_id: u32,
    account: String,
    chars: Vec<data::model::char_data::CharData>,
    send_list: bool,
) {
    // Top up the `CharInfoTable` equivalent (G30). This is also the create
    // path: the client reloads its character list right after a successful
    // creation, so a brand-new character becomes mailable here without the
    // create command having to round-trip its freshly assigned id back.
    for c in &chars {
        crate::game_loop::mail::on_character_created(world, &c.name, c.object_id);
    }
    // Java `CharSelectionInfo.loadCharacterSelectInfo`'s
    // `OFFLINE_DISCONNECT_SAME_ACCOUNT` branch: seeing the list for an account
    // evicts that account's unattended shops. Off on this dist.
    let ids: Vec<i32> = chars.iter().map(|c| c.object_id).collect();
    crate::game_loop::commerce::offline_trade::on_character_list(world, &ids);
    let mut s = match world.clients.remove(&client_id) {
        Some(ClientSession::Authenticated(s)) => s.into_lobby(chars),
        Some(ClientSession::InLobby(mut s)) => {
            s.set_chars(chars);
            s
        }
        other => {
            // Client vanished mid-load; put back whatever was there.
            if let Some(cs) = other {
                world.clients.insert(client_id, cs);
            }
            return;
        }
    };
    let active_id = std::mem::replace(&mut s.state.next_active_id, -1);
    if send_list {
        let body = server_packets::char_selection_info(
            &account,
            s.play_ok1(),
            &s.state.chars,
            active_id,
            &server_packets::CharSelectCtx {
                max_characters: world.max_characters_per_account,
                exp: &world.data.experience,
                olympiad: &world.olympiad,
                rate_vitality_exp_multiplier: world.cfg.rates.rate_vitality_exp_multiplier,
                balthus_knights: crate::game_loop::admin::premium::may_start_balthus_knight(
                    world, &account,
                ),
            },
        );
        s.send(body);
    }
    world.clients.insert(client_id, ClientSession::InLobby(s));
}

/// One record in the `accounting` category — Java's `accounting` logger:
/// who came and went, and what they did to their characters at the lobby.
///
/// Ungated on purpose: unlike chat and items, Java has no config switch for
/// accounting. The account is read off the session, and the character's name
/// off the world when the session is in game; a caller that knows a name the
/// world does not (the lobby) passes it.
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

/// Port of `doKickPlayer`: the login server saw a second login for an
/// account that is on this server. Java runs
/// `Disconnection.storeAndDeleteWith("logged in to two places")` on the old
/// client, so the character is saved and leaves the world
/// before the new client can load it. Only dropping the session left the
/// character in the world unsaved, and the new login read the last periodic
/// save back from the database (issue #68).
///
/// Java's `isDetached()` arm (an offline trader) never applies here: a
/// client going offline-trade leaves `accounts_in_gameserver`.
pub(crate) fn handle_kick(world: &mut World, account: String) {
    if let Some(&client_id) = world.login.accounts_in_gameserver.get(&account) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_ARE_LOGGED_IN_TO_TWO_PLACES_IF_YOU_SUSPECT_ACCOUNT_THEFT_WE_RECOMMEND_CHANGING_YOUR_PASSWORD_SCANNING_YOUR_COMPUTER_FOR_VIRUSES_AND_USING_AN_ANTI_VIRUS_SOFTWARE,
        );
        info!("GameLoop: '{account}' kicked by login (second login).");
        // `ACCOUNTING_LOGGER.info("Kicked by login, " + client)`.
        record_accounting(world, client_id, "kicked_by_login", None);
        // Saves and removes the character, drops the session and the
        // account entry, and sends `PlayerLogout` — at once, fighting or not.
        drop_session(world, client_id, false);
        return;
    }
    // Not in game: Java only answers `sendLogout`. A client of that account
    // still waiting on its `PlayerAuthResponse` keeps waiting for it (Java
    // leaves `_waitingClients` alone here), rather than being forgotten and
    // left hanging at the loading screen.
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::PlayerLogout { account });
}
