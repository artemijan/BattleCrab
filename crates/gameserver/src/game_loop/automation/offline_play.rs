//! Offline play — port of `handlers/chat/commands/voiced/OfflinePlay`,
//! `Player.startOfflinePlay`, `data/sql/OfflinePlayTable` and the
//! `AntiFeedManager.OFFLINE_PLAY` count.
//!
//! An offline player is a character whose client left while auto play kept
//! running. Java detaches the `GameClient` (or, for one restored at boot, has
//! none) and the `Player` goes on hunting. The port keeps a session in
//! `World::clients` for it: the detached one, or a clientless one
//! ([`Session::without_client`]) for a restored player. Either queue reaches
//! no one. Auto play and auto use act through client ids, as they do for a
//! connected player, so they need one. [`OfflinePlay`] on the `Player` records
//! which case it is, for the `isOnlineInt()` readers.
//!
//! The rows are `character_offline_play` (the auto-use settings, by type) and
//! `character_offline_play_group` (the parties, written at shutdown).
//!
//! Quirks kept:
//! - The premium cap is tried before the ordinary one, and a premium player
//!   who passes it is counted again against the ordinary cap. Either refusal
//!   names the ordinary cap's limit.
//! - Any login from an address frees one of its offline-play slots, whoever
//!   took it.
//! - `CharacterSelect`'s premium cap is tried against the client of the
//!   character it has just removed from the world, which for a restored
//!   player (or a shop, whose client the port does not keep) is none, so the
//!   cap refuses the login.
//! - The boot restore colours the name on `OfflineSetNameColor` (the shops'
//!   switch) with `OfflinePlayNameColor`, does not restore the auto-play
//!   window's settings (the defaults apply), and gives a restored party's
//!   leader no link to the party, as `new Party(leader, …)` alone does not.
//! - A restored player with the custom auto potions on is put in that loop,
//!   which drops it on its next pass (`isOnlineInt() == 0`).
//!
//! Java's `setRunning()` at restore has nothing to do here: players spawn
//! running. The account's other characters are not loaded for a restored
//! player; only a freight send from its own client reads them.

use crate::game_loop::helpers::{self, client_for_player, send_message, send_to_client};
use crate::model::components::player::AutoUseSettings;
use crate::model::{OfflinePlay, Player};
use crate::network::server_packets as sp;
use crate::session::{ClientSession, Session};
use crate::world::World;

/// `OfflinePlayTable`'s row types.
const TYPE_ACTIVE_SOULSHOT: i32 = 0;
const TYPE_AUTO_SUPPLY_ITEM: i32 = 1;
const TYPE_AUTO_BUFF: i32 = 2;
const TYPE_AUTO_SKILL: i32 = 3;
const TYPE_AUTO_ACTION: i32 = 4;
const TYPE_AUTO_POTION_ITEM: i32 = 5;
const TYPE_AUTO_PET_POTION_ITEM: i32 = 6;
/// `config/Custom/AutoPotions.ini`'s loop.
const TYPE_CUSTOM_AUTO_POTION_SYSTEM: i32 = 100;

/// `ExShowScreenMessage(text, 5000)`: the top centre, five seconds.
const SCREEN_MESSAGE_TIME_MS: i32 = 5000;
const TOP_CENTER: i32 = 2;

/// Java `Player.isOfflinePlay()`.
pub(crate) fn is_offline_play(world: &World, oid: i32) -> bool {
    offline_play(world, oid).is_some()
}

/// What became of an offline player's client, or `None`.
pub(crate) fn offline_play(world: &World, oid: i32) -> Option<OfflinePlay> {
    world
        .objects
        .get_component::<Player>(&oid)
        .and_then(|p| p.offline_play)
}

// ---------------------------------------------------------------------------
// The `.offlineplay` voiced command and its confirmation
// ---------------------------------------------------------------------------

/// `OfflinePlay.onCommand`: the refusals, each a screen message and a chat
/// line (or a system message), then `OFFLINE_PLAY` pended and the `S1_3`
/// "Do you wish to exit and continue auto play?" asked.
pub(crate) fn handle_voiced(world: &mut World, client_id: u32, oid: i32, command: &str) {
    if command != "offlineplay" || !world.cfg.offline_play.enable_command {
        return;
    }
    let refusal = if world.cfg.offline_play.premium
        && !crate::game_loop::admin::premium::has_premium_status(world, oid)
    {
        Some("This command is only available to premium players.")
    } else if !super::play::settings(world, oid).active {
        Some("You need to enable auto play before exiting.")
    } else if in_vehicle_or_peace(world, oid) {
        send_to_client(
            world,
            client_id,
            sp::ex_show_screen_message(
                "You may not log out from this location.",
                TOP_CENTER,
                SCREEN_MESSAGE_TIME_MS,
            ),
        );
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_MAY_NOT_LOG_OUT_FROM_THIS_LOCATION,
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    } else if registered_on_event(world, oid) {
        Some("Cannot use this command while registered on an event.")
    } else if crate::game_loop::character::prison::is_prisoner(world, oid) {
        Some("Cannot use this command while you are prisoner.")
    } else {
        None
    };
    if let Some(text) = refusal {
        send_to_client(
            world,
            client_id,
            sp::ex_show_screen_message(text, TOP_CENTER, SCREEN_MESSAGE_TIME_MS),
        );
        send_message(world, client_id, text);
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.offline_play_dialog = true;
    }
    send_to_client(
        world,
        client_id,
        sp::confirm_dlg_text("Do you wish to exit and continue auto play?"),
    );
}

/// `isInVehicle() || isInsideZone(ZoneId.PEACE)`.
fn in_vehicle_or_peace(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::boat::InVehicle>(&oid)
        || crate::game_loop::space::zones::has_zone_flag(
            world,
            oid,
            crate::data::zone_data::ZoneKind::Peace,
        )
}

/// `isRegisteredOnEvent()`.
fn registered_on_event(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.registered_on_event)
}

/// `DlgAnswer`'s `S1_3` branch for `PlayerAction.OFFLINE_PLAY`, claimed
/// whenever that action was pending. On "yes", with the command still on, the
/// checks run again with chat lines only (the prison check is not among
/// them), the olympiad registration is dropped and the player goes offline.
pub(crate) fn handle_answer(world: &mut World, client_id: u32, message_id: i32, yes: bool) -> bool {
    if message_id != sp::S1_3_MESSAGE_ID {
        return false;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return false;
    };
    let pending = world
        .objects
        .get_component_mut::<Player>(&oid)
        .is_some_and(|p| std::mem::take(&mut p.offline_play_dialog));
    if !pending {
        return false;
    }
    if !yes || !world.cfg.offline_play.enable_command {
        return true;
    }
    if world.cfg.offline_play.premium
        && !crate::game_loop::admin::premium::has_premium_status(world, oid)
    {
        send_message(
            world,
            client_id,
            "This command is only available to premium players.",
        );
        return true;
    }
    if !super::play::settings(world, oid).active {
        send_message(
            world,
            client_id,
            "You need to enable auto play before exiting.",
        );
        return true;
    }
    if in_vehicle_or_peace(world, oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_MAY_NOT_LOG_OUT_FROM_THIS_LOCATION,
        );
        return true;
    }
    if registered_on_event(world, oid) {
        send_message(
            world,
            client_id,
            "Cannot use this command while registered on an event.",
        );
        return true;
    }
    crate::game_loop::olympiad::unregister(world, oid);
    start_offline_play(world, client_id, oid);
    true
}

/// `Player.startOfflinePlay`: past the per-IP caps, the client is told to
/// leave and the player stays: name colour, one abnormal effect at random,
/// `broadcastUserInfo`, and the rows stored for the next boot. The caps'
/// `removePlayer(GAME_ID)` is the character-select count skipping offline
/// players.
pub(crate) fn start_offline_play(world: &mut World, client_id: u32, oid: i32) {
    let ip = session_ip(world, client_id);
    let premium_max = world.cfg.dualbox.max_offline_play_premium_per_ip;
    let max = world.cfg.dualbox.max_offline_play_per_ip;
    let refused = (crate::game_loop::admin::premium::has_premium_status(world, oid)
        && premium_max > 0
        && !try_add(world, ip.as_deref(), premium_max))
        || (max > 0 && !try_add(world, ip.as_deref(), max));
    if refused {
        let limit = world.cfg.dualbox.limit_shown(ip.as_deref(), max);
        send_message(
            world,
            client_id,
            &format!("Only {limit} offline players allowed per IP."),
        );
        return;
    }
    send_to_client(world, client_id, sp::leave_world());
    if world.cfg.offline_play.set_name_color {
        let color = world.cfg.offline_play.name_color;
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.name_color = color;
        }
    }
    start_random_abnormal(world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.offline_play = Some(OfflinePlay::Detached);
    }
    if world.cfg.offline_play.restore_offliners {
        store_offline_play(world, oid);
    }
    let name = helpers::player_name_or_empty(world, oid);
    tracing::info!("GameLoop: '{name}' entered offline play.");
}

/// `startAbnormalVisualEffect(OFFLINE_PLAY_ABNORMAL_EFFECTS.get(Rnd.get(size)))`.
fn start_random_abnormal(world: &mut World, oid: i32) {
    let n = world.cfg.offline_play.abnormal_effects.len();
    if n == 0 {
        return;
    }
    let pick = world.cfg.offline_play.abnormal_effects[world.roll(n as i32) as usize];
    crate::game_loop::admin::effects::set_admin_visual(world, oid, pick, true);
}

// ---------------------------------------------------------------------------
// `AntiFeedManager.OFFLINE_PLAY`
// ---------------------------------------------------------------------------

/// The address of a session, `None` without one or for a clientless one
/// (Java's `client == null`).
fn session_ip(world: &World, client_id: u32) -> Option<String> {
    let cs = world.clients.get(&client_id)?;
    if let ClientSession::InGame(s) = cs
        && offline_play(world, s.player_object_id()) == Some(OfflinePlay::Restored)
    {
        return None;
    }
    Some(cs.addr().ip().to_string())
}

/// `tryAddClient(OFFLINE_PLAY, client, max)`. The event is registered only
/// with the command on; a null client or an unregistered event refuses.
fn try_add(world: &mut World, ip: Option<&str>, max: i32) -> bool {
    let Some(ip) = ip else {
        return false;
    };
    if !world.cfg.offline_play.enable_command {
        return false;
    }
    let allowance = max + world.cfg.dualbox.whitelist.get(ip).copied().unwrap_or(0);
    let count = world.offline_play_ips.entry(ip.to_string()).or_insert(0);
    // Java: `connectionCount.get() + 1 <= max + whitelist`.
    if *count < allowance {
        *count += 1;
        true
    } else {
        false
    }
}

/// `removeClient(OFFLINE_PLAY, client)`.
fn remove(world: &mut World, ip: Option<&str>) {
    let Some(ip) = ip else {
        return;
    };
    if !world.cfg.offline_play.enable_command {
        return;
    }
    if let Some(count) = world.offline_play_ips.get_mut(ip) {
        *count -= 1;
        if *count == 0 {
            world.offline_play_ips.remove(ip);
        }
    }
}

// ---------------------------------------------------------------------------
// The login side
// ---------------------------------------------------------------------------

/// `EnterWorld`: the `OfflinePlay` handler's `ON_PLAYER_LOGIN` announcement,
/// and `removePlayer(OFFLINE_PLAY, player)` for the new client's address.
pub(crate) fn on_enter_world(world: &mut World, client_id: u32) {
    let cfg = &world.cfg.offline_play;
    if cfg.enable_command && !cfg.login_message.is_empty() {
        let text = cfg.login_message.clone();
        send_to_client(
            world,
            client_id,
            sp::creature_say(
                0,
                crate::enums::ChatType::Announcement,
                "OfflinePlay",
                &text,
                None,
                None,
            ),
        );
    }
    let ip = session_ip(world, client_id);
    remove(world, ip.as_deref());
}

/// `CharSelectionInfo`'s `OFFLINE_PLAY_DISCONNECT_SAME_ACCOUNT` branch: the
/// account's offline players leave the world.
pub(crate) fn on_character_list(world: &mut World, char_ids: &[i32]) {
    if !world.cfg.offline_play.disconnect_same_account {
        return;
    }
    for &char_id in char_ids {
        if is_offline_play(world, char_id) {
            crate::game_loop::net::store_and_delete(world, char_id, None);
        }
    }
}

/// `CharacterSelect`'s "Disconnect offline trader": a character still in the
/// world (an offline shop or player) is removed before its owner enters,
/// dropping its offline-play rows if it was auto playing. Returns the
/// removed player's premium status and client address, which the premium
/// cap reads next.
pub(crate) fn evict_on_select(world: &mut World, char_id: i32) -> Option<(bool, Option<String>)> {
    if !world.objects.has_component::<Player>(&char_id) {
        return None;
    }
    if world.cfg.offline_play.restore_offliners && super::play::settings(world, char_id).active {
        remove_offline_play(world, char_id);
    }
    let premium = crate::game_loop::admin::premium::has_premium_status(world, char_id);
    let ip = client_for_player(world, char_id).and_then(|cid| session_ip(world, cid));
    crate::game_loop::net::store_and_delete(world, char_id, None);
    Some((premium, ip))
}

/// `CharacterSelect`'s premium cap, tried against the removed character's
/// client: `true` when it refuses, the limit read for the new client.
pub(crate) fn premium_cap_refuses(
    world: &mut World,
    evicted: Option<(bool, Option<String>)>,
    new_ip: &str,
) -> Option<i32> {
    let max = world.cfg.dualbox.max_offline_play_premium_per_ip;
    let (premium, ip) = evicted?;
    if premium && max > 0 && !try_add(world, ip.as_deref(), max) {
        return Some(world.cfg.dualbox.limit_shown(Some(new_ip), max));
    }
    None
}

// ---------------------------------------------------------------------------
// `OfflinePlayTable`
// ---------------------------------------------------------------------------

/// `storeOfflinePlay`: the soulshots, the auto-use lists, the two potions
/// when set, and the custom auto potions when this player is in that loop.
pub(crate) fn store_offline_play(world: &World, oid: i32) {
    let mut entries: Vec<(i32, i32)> = Vec::new();
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        entries.extend(p.auto_shots.iter().map(|&id| (TYPE_ACTIVE_SOULSHOT, id)));
    }
    let s = super::use_items::settings(world, oid);
    entries.extend(s.supply_items.iter().map(|&id| (TYPE_AUTO_SUPPLY_ITEM, id)));
    entries.extend(s.buffs.iter().map(|&id| (TYPE_AUTO_BUFF, id)));
    entries.extend(s.skills.iter().map(|&id| (TYPE_AUTO_SKILL, id)));
    entries.extend(s.actions.iter().map(|&id| (TYPE_AUTO_ACTION, id)));
    if s.potion_item > 0 {
        entries.push((TYPE_AUTO_POTION_ITEM, s.potion_item));
    }
    if s.pet_potion_item > 0 {
        entries.push((TYPE_AUTO_PET_POTION_ITEM, s.pet_potion_item));
    }
    if world.cfg.auto_potions.enabled && world.auto_potion_players.contains(&oid) {
        entries.push((TYPE_CUSTOM_AUTO_POTION_SYSTEM, 0));
    }
    let _ = world.db.send(crate::db::DbCommand::StoreOfflinePlay {
        char_id: oid,
        entries,
    });
}

/// `removeOfflinePlay`.
pub(crate) fn remove_offline_play(world: &World, oid: i32) {
    let _ = world
        .db
        .send(crate::db::DbCommand::RemoveOfflinePlay { char_id: oid });
}

/// `storeOfflineGroups`, at shutdown: every auto-playing party member whose
/// leader auto plays too, offline or not.
pub(crate) fn store_offline_groups(world: &World) {
    if !world.cfg.offline_play.restore_offliners || !world.cfg.auto_play.assist_leader {
        return;
    }
    let mut players: Vec<i32> = world.in_game_player_oids().collect();
    players.sort_unstable();
    let mut rows = Vec::new();
    for oid in players {
        if !super::play::settings(world, oid).active {
            continue;
        }
        let Some(party) = world
            .objects
            .get_component::<crate::model::components::social::PartyRef>(&oid)
            .and_then(|r| world.parties.get(&r.0))
        else {
            continue;
        };
        let leader = party.leader();
        if leader != oid && super::play::settings(world, leader).active {
            rows.push((leader, oid, party.distribution.id()));
        }
    }
    let _ = world
        .db
        .send(crate::db::DbCommand::StoreOfflinePlayGroups { rows });
    tracing::info!("GameLoop: offline play groups stored.");
}

/// `GameServer`'s `restoreOfflinePlayers()`, with the command on and
/// `RestoreAutoPlayOffliners`: every stored player back in the world with its
/// auto-use settings, offline, auto playing; then, with `AssistLeader`, the
/// parties whose leader is in the world, and the group rows cleared.
pub(crate) fn restore_offline_players(
    world: &mut World,
    players: Vec<crate::db::OfflinePlayRow>,
    groups: Vec<(i32, Vec<(i32, i32)>)>,
) {
    let cfg = world.cfg.offline_play.clone();
    if !cfg.enable_command || !cfg.restore_offliners {
        return;
    }
    let mut restored = 0usize;
    for row in players {
        let oid = row.char.object_id;
        if world.objects.has_component::<Player>(&oid) {
            continue;
        }
        let account = row.char.account_name.clone();
        crate::game_loop::net::spawn_stored(world, &row.char, |_| {});
        let session = Session::without_client(account, oid);
        world
            .clients
            .insert(session.client_id, ClientSession::InGame(session));
        restore_entries(world, oid, &row.entries);
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.offline_play = Some(OfflinePlay::Restored);
            if world.cfg.offline_trade.set_name_color {
                p.name_color = cfg.name_color;
            }
        }
        start_random_abnormal(world, oid);
        super::play::start_auto_play(world, oid);
        super::use_items::start_auto_use_task(world, oid);
        restored += 1;
    }
    tracing::info!("GameLoop: restored {restored} offline auto player(s).");

    if world.cfg.auto_play.assist_leader {
        let mut parties = 0usize;
        for (leader, members) in groups {
            if !world.objects.has_component::<Player>(&leader) {
                continue;
            }
            parties += 1;
            let mut party_id = None;
            for (member, kind) in members {
                if !world.objects.has_component::<Player>(&member) {
                    continue;
                }
                let id = match party_id {
                    Some(id) => id,
                    None => {
                        // `PartyDistributionType.findById` of an unknown id
                        // is null, which Java's party would trip over later.
                        let Some(rule) = crate::model::party::LootRule::from_id(kind) else {
                            break;
                        };
                        let id = world.next_party_id;
                        world.next_party_id += 1;
                        let seq = world.next_request_seq();
                        world
                            .parties
                            .insert(id, crate::model::party::Party::new(leader, rule, seq));
                        party_id = Some(id);
                        id
                    }
                };
                crate::game_loop::party::add_party_member(world, id, member);
            }
        }
        tracing::info!("GameLoop: restored {parties} offline group(s).");
    }
    let _ = world.db.send(crate::db::DbCommand::ClearOfflinePlayGroups);
}

/// The `LOAD_PLAYER` rows, by type: straight into the lists, as Java's
/// restore writes the settings holder without starting anything.
fn restore_entries(world: &mut World, oid: i32, entries: &[(i32, i32)]) {
    let mut s = world
        .objects
        .get_component::<AutoUseSettings>(&oid)
        .cloned()
        .unwrap_or_default();
    let mut shots: Vec<i32> = Vec::new();
    for &(kind, id) in entries {
        let set = match kind {
            TYPE_ACTIVE_SOULSHOT => Some(&mut shots),
            TYPE_AUTO_SUPPLY_ITEM => Some(&mut s.supply_items),
            TYPE_AUTO_BUFF => Some(&mut s.buffs),
            TYPE_AUTO_ACTION => Some(&mut s.actions),
            TYPE_AUTO_SKILL => {
                s.skills.push(id);
                None
            }
            TYPE_AUTO_POTION_ITEM => {
                s.potion_item = id;
                None
            }
            TYPE_AUTO_PET_POTION_ITEM => {
                s.pet_potion_item = id;
                None
            }
            TYPE_CUSTOM_AUTO_POTION_SYSTEM => {
                if world.cfg.auto_potions.enabled {
                    world.auto_potion_players.insert(oid);
                }
                None
            }
            _ => None,
        };
        if let Some(set) = set
            && !set.contains(&id)
        {
            set.push(id);
        }
    }
    world.objects.add_components(&oid, s);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        for id in shots {
            if !p.auto_shots.contains(&id) {
                p.auto_shots.push(id);
            }
        }
    }
}
