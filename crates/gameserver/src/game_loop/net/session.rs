//! The session lifecycle: network events (connect/receive/disconnect),
//! restart/logout, the login-link handshake, character-list load and kick.

use super::henna_rows;
use super::packets_handled;
use super::reuses_to_save;
use super::store_and_remove_player;
use crate::db;
use crate::game_loop::character::inventory;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::helpers::send_to_client;
use crate::loginlink::LoginLinkCommand;
use crate::loginlink::LoginLinkEvent;
use crate::network::NetEvent;
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::session::Session;
use crate::world::World;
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
                // If the save path trips over the same corrupted state,
                // fall back to dropping the raw session (closes the
                // socket, skips the store).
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
        }
        NetEvent::ProtocolVersion { client_id, version } => {
            world.protocol_versions.insert(client_id, version);
        }
        NetEvent::Disconnected { client_id } => {
            on_disconnect(world, client_id);
        }
    }
}

/// Port of `Player.canLogout`, in Java's order:
/// * `hasItemRequest()` ([`crate::game_loop::helpers::has_item_request`]);
/// * `isSubclassLocked()` — Java holds the lock across one `addSubClass` /
///   `modifySubClass` / `setActiveClass` call, which on the single game
///   thread no packet can interrupt, so it is never seen here;
/// * the attack stance, with the `GMRestartFighting` exemption
///   (`!(isGM() && GM_RESTART_FIGHTING)`);
/// * `isRegisteredOnEvent()` — registered for, or taking part in, an event.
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
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.registered_on_event || p.on_event)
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
    let oid = s.player_object_id();
    // "Unregister from olympiad."
    if world.olympiad.is_registered(oid) {
        crate::game_loop::olympiad::unregister(world, oid);
    }
    // Java: `if (!enteredOfflineMode(player)) { storeMe().deleteMe(); }` — a
    // player with a store open stays behind as an unattended shop. Java then
    // still writes RestartResponse/CharSelectionInfo to the now-closed client;
    // the port simply stops here, which is the same observable outcome.
    if crate::game_loop::commerce::offline_trade::enter_offline_mode(world, client_id) {
        return;
    }
    restart_to_character_select(world, client_id);
}

/// The tail of `RequestRestart`, which the class-change coupon's
/// `clientRestart` also runs: `Disconnection.storeAndDelete`, the session
/// back to `AUTHENTICATED`, `RestartResponse.TRUE` and a fresh
/// `CharSelectionInfo`. No-op for a client that is not in game.
pub(crate) fn restart_to_character_select(world: &mut World, client_id: u32) {
    let Some(ClientSession::InGame(s)) = world.clients.remove(&client_id) else {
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
/// AUTHENTICATED + IN_GAME), where it just disconnects. Unlike restart,
/// Essence has no `canLogout` gate here ("Protocol 338: You can exit game any
/// time").
pub(crate) fn handle_logout(world: &mut World, client_id: u32) {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            // "Unregister from olympiad."
            let oid = s.player_object_id();
            if world.olympiad.is_registered(oid) {
                crate::game_loop::olympiad::unregister(world, oid);
            }
            // Java `Logout`: a player with a store open becomes an offline
            // shop instead of leaving the world.
            if crate::game_loop::commerce::offline_trade::enter_offline_mode(world, client_id) {
                return;
            }
            let Some(ClientSession::InGame(s)) = world.clients.remove(&client_id) else {
                unreachable!("checked above");
            };
            leave_world(world, s.player_object_id());
            info!("GameLoop: '{}' logged out.", s.account());
            // Dropping the session closes the socket after the queued packet
            // is flushed; the resulting `Disconnected` event runs the login
            // notify in `on_disconnect`.
            s.send(server_packets::leave_world());
        }
        Some(_) => {
            // No player: Java `client.disconnect()`.
            world.clients.remove(&client_id);
        }
        None => {}
    }
}

/// Clean up a disconnected client and inform the login server.
pub(crate) fn on_disconnect(world: &mut World, client_id: u32) {
    // Flush any item losses this player noted before the session is torn down —
    // after removal the inventory is gone and the per-tick drain would never
    // see them. The last thing someone does before vanishing is exactly what an
    // audit gets asked about.
    inventory::drain_item_audit(world);

    // Java `GameClient.onDisconnection` → the `accounting` logger. Recorded
    // first, while the account and character are still reachable through the
    // session. Ungated on purpose: unlike chat and items, Java has no config
    // switch for accounting — who connected, and when, is always kept.
    {
        let (account, char_name) = match world.clients.get(&client_id) {
            Some(ClientSession::InGame(s)) => (
                Some(s.account().to_string()),
                world
                    .objects
                    .get_component::<crate::model::Player>(&s.player_object_id())
                    .map(|p| p.name.clone()),
            ),
            Some(ClientSession::Entering(s)) => (Some(s.account().to_string()), None),
            _ => (None, None),
        };
        commons::audit::record(
            commons::audit::Category::Accounting,
            serde_json::json!({
                "event": "disconnect",
                "account": account,
                "char_name": char_name,
                "client_id": client_id,
            }),
        );
    }

    // Unexpected disconnect while a character is loaded: persist it (Java
    // `GameClient.onDisconnection` → `Disconnection.storeMe().deleteMe()`).
    // In `Entering` the Player is still held by the session, not the world.
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => {
            let oid = s.player_object_id();
            // Java `GameClient.onDisconnection`: the account logout is sent
            // either way, but a player already in offline mode is *not*
            // deleted. An offline shop's session is gone before the socket
            // event, so that only guards a redundant event. An offline
            // player keeps its detached session, so the client is not
            // forgotten either.
            if crate::game_loop::automation::offline_play::is_offline_play(world, oid) {
                release_login_account(world, client_id);
                return;
            }
            if !crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid) {
                leave_world(world, oid);
            }
        }
        Some(ClientSession::Entering(s)) => {
            // The Player is still held by the session, not the world store, so
            // build the full save straight from the loaded `PlayerData`. It must
            // carry every child collection: `store_player` reconciles them, so an
            // items/skills-empty save here would wipe the just-loaded character.
            let b = s.player();
            let (challenge_points, challenge_recharges) =
                crate::game_loop::items::enchant::challenge_rows(&b.challenge_points);
            let _ = world.db.send(db::DbCommand::StorePlayer {
                save: Box::new(db::PlayerSaveData {
                    // Unconditional here, unlike the periodic save: this is the
                    // logout/disconnect store, which is Java's `storeMe()` path
                    // rather than `autoSave()`, and the comment above says why
                    // an items-empty save would be destructive.
                    store_items: true,
                    base: db::PlayerSnapshot::of(
                        &b.player,
                        &b.position,
                        &b.vitals,
                        &b.player_vitals,
                    ),
                    // No summon can exist before entering the world, so the
                    // rows loaded at login are still current — but they must be
                    // written back, since `store_player` reconciles.
                    pets: b.pets.0.values().cloned().collect(),
                    summons: b.summons.0.clone(),
                    daily_missions: b.daily_missions.0.values().copied().collect(),
                    purge: crate::game_loop::character::subjugation::rows_of(&b.purge),
                    challenge_points,
                    challenge_recharges,
                    henna_potens: b.henna_potentials.rows(),
                    spirits: b.elemental_spirits.rows(),
                    // Java's `deleteMe` would store the unrestored defaults
                    // over the rows; leaving them alone is the safe half.
                    aden_lab: Vec::new(),
                    // Restored at load, as Java's is.
                    random_craft: crate::game_loop::character::random_craft::row(&b.random_craft),
                    achievement_box: world.cfg.achievement_box.enabled.then(|| {
                        crate::game_loop::character::achievement_box::row_of(&b.achievement_box)
                    }),
                    hunt_pass: world.cfg.hunt_pass.enabled.then(|| {
                        (
                            b.player.account.clone(),
                            crate::game_loop::character::hunt_pass::row_of(&b.hunt_pass),
                        )
                    }),
                    items: b
                        .inventory
                        .to_rows()
                        .into_iter()
                        .chain(b.warehouse.to_rows())
                        .chain(b.freight.to_rows())
                        .chain(b.penalty_items.to_rows())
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
                    skills_by_index: Default::default(),
                    hennas_by_index: Default::default(),
                    shortcuts_by_index: Default::default(),
                    class_index: 0,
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
                    shortcuts: b.shortcuts.0.values().cloned().collect(),
                    macros: b.macros.entries.clone(),
                    quests: b.quests.0.clone(),
                    skill_reuses: reuses_to_save(world, Some(&b.reuses)),
                    item_reuses: crate::game_loop::items::item_reuse::rows_to_save(
                        world,
                        Some(&b.item_reuses),
                    ),
                    // This character never spawned, so its buffs were never
                    // applied — they're still the untouched rows the select path
                    // loaded. Write them straight back: running them through
                    // `buffs_to_save` (which reads the empty live `Buffs`
                    // component) would silently drop every buff of anyone who
                    // disconnects between char-select and enter-world.
                    skill_buffs: b.pending_buffs.clone(),
                }),
            });
        }
        _ => {}
    }
    world.clients.remove(&client_id);
    world.hwids.remove(&client_id); // Java `GameClient` hardware info dies with the connection (G31).
    world.secondary_auth.remove(&client_id);
    world.protocol_versions.remove(&client_id); // same lifetime — it is the connection's, not the character's.
    world.client_traces.remove(&client_id);
    release_login_account(world, client_id);
    debug!(
        "GameLoop: client {client_id} disconnected ({} online).",
        world.clients.len()
    );
}

/// Java `Player.isInOfflineMode()` (`_client == null || isDetached()`) for a
/// player in the world: an offline shop, which has no session, or an
/// offline player, whose session reaches no one.
pub(crate) fn is_in_offline_mode(world: &World, oid: i32) -> bool {
    crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid)
        || crate::game_loop::automation::offline_play::is_offline_play(world, oid)
}

/// `LoginServerThread.sendLogout`: the account this client played leaves the
/// login server's in-game list.
pub(crate) fn release_login_account(world: &mut World, client_id: u32) {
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

/// The team events' `onPlayerLogout` listeners (a participant dropped, a
/// team left empty forfeits; nothing off-event), then `storeMe` and
/// `deleteMe`. The session, if any, is already gone.
fn leave_world(world: &mut World, oid: i32) {
    crate::game_loop::events::tvt::on_player_logout(
        world,
        &crate::game_loop::events::ctf::CTF,
        oid,
    );
    crate::game_loop::events::tvt::on_player_logout(
        world,
        &crate::game_loop::events::tvt::TVT,
        oid,
    );
    crate::game_loop::events::deathmatch::on_player_logout(world, oid);
    store_and_remove_player(world, oid);
}

/// `Disconnection.of(player).storeAndDelete()`, or `storeAndDeleteWith(packet)`
/// with one, for a player removed by the server: its session (detached or
/// connected) is dropped after the packet, and an offline shop stops being
/// one. Does nothing for a player not in the world.
pub(crate) fn store_and_delete(world: &mut World, oid: i32, packet: Option<Vec<u8>>) {
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    if let Some(client_id) = world.clients.client_of_player(oid)
        && let Some(s) = world.clients.remove(&client_id)
    {
        if let Some(packet) = packet {
            s.send(packet);
        }
        world.hwids.remove(&client_id);
        world.secondary_auth.remove(&client_id);
        world.protocol_versions.remove(&client_id);
        world.client_traces.remove(&client_id);
    }
    world.offline_traders.remove(&oid);
    leave_world(world, oid);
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
        }
        LoginLinkEvent::PlayerAuthResponse { account, authed } => {
            handle_player_auth_response(world, account, authed);
        }
        LoginLinkEvent::KickPlayer { account } => handle_kick(world, account),
        LoginLinkEvent::RequestCharacters { account } => {
            // Ask the DB thread; reply on the CharCount event.
            let _ = world.db.send(db::DbCommand::CountCharacters { account });
        }
        // `ChangePasswordResponse`: `World.getPlayer(character).sendMessage`.
        LoginLinkEvent::ChangePasswordResponse { character, message } => {
            if let Some(oid) = crate::game_loop::social::chat::player_by_name(world, &character) {
                crate::game_loop::helpers::send_message_to_player(world, oid, &message);
            }
        }
        LoginLinkEvent::Failed { reason } => {
            warn!("GameLoop: login-server registration failed (reason {reason}).");
        }
    }
}

/// Port of the `PlayerAuthResponse` (0x03) branch of `LoginServerThread.run`.
pub(crate) fn handle_player_auth_response(world: &mut World, account: String, authed: bool) {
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
                s.client_id,
                s.account()
            );
            world
                .clients
                .insert(client_id, ClientSession::Authenticated(s));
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
    chars: Vec<crate::db::CharData>,
    send_list: bool,
) {
    // Top up the `CharInfoTable` equivalent (G30). This is also the create
    // path: the client reloads its character list right after a successful
    // creation, so a brand-new character becomes mailable here without the
    // create command having to round-trip its freshly assigned id back.
    for c in &chars {
        crate::game_loop::mail::on_character_created(world, &c.name, c.object_id);
        crate::game_loop::mail::set_char_info(world, c.object_id, &c.name, c.level, c.class_id);
    }
    // Java `CharSelectionInfo.loadCharacterSelectInfo`'s
    // `OFFLINE_DISCONNECT_SAME_ACCOUNT` branch: seeing the list for an account
    // evicts that account's unattended shops, and its
    // `OFFLINE_PLAY_DISCONNECT_SAME_ACCOUNT` one its offline players. Both off
    // on this dist.
    let ids: Vec<i32> = chars.iter().map(|c| c.object_id).collect();
    crate::game_loop::commerce::offline_trade::on_character_list(world, &ids);
    crate::game_loop::automation::offline_play::on_character_list(world, &ids);
    let s = match world.clients.remove(&client_id) {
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
    if send_list {
        let body = server_packets::char_selection_info(
            &account,
            s.play_ok1(),
            &s.state.chars,
            -1,
            &server_packets::CharSelectCtx {
                max_characters: world.max_characters_per_account,
                exp: &world.data.experience,
                olympiad: &world.olympiad,
                rate_vitality_exp_multiplier: world.cfg.rates.rate_vitality_exp_multiplier,
                server_id: world.login.server_id.unwrap_or_default(),
                transmog: world.cfg.transmog.enabled,
                styles: &world.data.character_styles,
            },
        );
        s.send(body);
    }
    world.clients.insert(client_id, ClientSession::InLobby(s));
}

/// Port of `doKickPlayer`: disconnect the account's client and notify login.
pub(crate) fn handle_kick(world: &mut World, account: String) {
    if let Some(&client_id) = world.login.accounts_in_gameserver.get(&account) {
        world.clients.remove(&client_id); // disconnect
    }
    world.login.accounts_in_gameserver.remove(&account);
    world.login.waiting.remove(&account);
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::PlayerLogout { account });
}
