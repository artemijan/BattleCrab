//! Port of the friend system: `clientpackets/friend/*` (invite, answer,
//! delete, list, message, detail, memo), `RequestExFriendListExtended` and
//! the enter/leave-world notifications. The block list lives in
//! [`block_list`]; its detail and memo packets share this file's code.

use crate::game_loop::character::requests;
use crate::game_loop::helpers::{
    client_for_player, player_name_or_empty, send_message, send_sm_to_player, send_to_player,
};
use crate::game_loop::social::chat::block_list;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::char_data::FriendInfo;
use data::model::components::social::{FriendMemos, Friends, TransactionKind};
use network::client_packets as cp;
use network::server_packets::{self, FriendEntry, SmParam, friend_status_mode, sm_ids};

use crate::game_loop::party::find_player_by_name;

fn is_online(world: &World, object_id: i32) -> bool {
    client_for_player(world, object_id).is_some()
}

/// A friend snapshot → the packet entry (live online flag; live level/class
/// when the friend is in the world).
fn entry_of(world: &World, info: &FriendInfo) -> FriendEntry {
    let online = is_online(world, info.char_id);
    let (level, class_id) = world
        .objects
        .get_component::<Player>(&info.char_id)
        .map(|p| (p.level, p.class_id))
        .unwrap_or((info.level, info.class_id));
    FriendEntry {
        char_id: info.char_id,
        name: info.name.clone(),
        level,
        class_id,
        online,
    }
}

/// The live `FriendInfo` snapshot of an in-world player.
fn info_of(world: &World, object_id: i32) -> Option<FriendInfo> {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| FriendInfo {
            char_id: object_id,
            name: p.name.clone(),
            level: p.level,
            class_id: p.class_id,
        })
}

/// The `L2FriendList` packet for a player's current snapshot.
pub(crate) fn l2_friend_list_packet(world: &World, friends: &Friends) -> Vec<u8> {
    let entries: Vec<FriendEntry> = friends.0.iter().map(|f| entry_of(world, f)).collect();
    server_packets::l2_friend_list(&entries)
}

// ---------------------------------------------------------------------------
// Enter / leave world notifications
// ---------------------------------------------------------------------------

/// `EnterWorld`'s friend block: SM 503 "your friend just logged in" to each
/// online friend. Java sends it after the clan and sponsor notices and before
/// `onPlayerEnter`, whose `notifyFriends(MODE_ONLINE)` is [`notify_online`].
pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    let name = player_name_or_empty(world, object_id);
    let sm = server_packets::system_message_with(
        sm_ids::YOUR_FRIEND_S1_JUST_LOGGED_IN,
        &[SmParam::Text(name)],
    );
    send_to_online_friends(world, object_id, &sm);
}

/// `Player.onPlayerEnter` → `notifyFriends(FriendStatus.MODE_ONLINE)`, after
/// `revalidateZone(true)` and before the zones' `onPlayerLoginInside`.
pub(crate) fn notify_online(world: &World, object_id: i32) {
    let name = player_name_or_empty(world, object_id);
    let status = server_packets::friend_status(friend_status_mode::ONLINE, &name, 0);
    send_to_online_friends(world, object_id, &status);
}

/// `packet` to each of `object_id`'s friends who is online.
fn send_to_online_friends(world: &World, object_id: i32, packet: &[u8]) {
    let Some(friends) = world.objects.get_component::<Friends>(&object_id) else {
        return;
    };
    for f in &friends.0 {
        if is_online(world, f.char_id) {
            send_to_player(world, f.char_id, packet.to_vec());
        }
    }
}

/// `PlayerStat.addLevel` → `notifyFriends(FriendStatus.MODE_LEVEL)`: every
/// online friend's list picks up the new level.
pub(crate) fn on_level_up(world: &World, object_id: i32) {
    let Some(friends) = world.objects.get_component::<Friends>(&object_id) else {
        return;
    };
    let level = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.level);
    let name = player_name_or_empty(world, object_id);
    let status = server_packets::friend_status(friend_status_mode::LEVEL, &name, level);
    for f in &friends.0 {
        if is_online(world, f.char_id) {
            send_to_player(world, f.char_id, status.clone());
        }
    }
}

/// `Player.setPlayerClass` → `notifyFriends(FriendStatus.MODE_CLASS)`: every
/// online friend's list picks up the new class.
pub(crate) fn on_class_change(world: &World, object_id: i32) {
    let Some(friends) = world.objects.get_component::<Friends>(&object_id) else {
        return;
    };
    let class_id = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.class_id);
    let name = player_name_or_empty(world, object_id);
    let status = server_packets::friend_status(friend_status_mode::CLASS, &name, class_id);
    for f in &friends.0 {
        if is_online(world, f.char_id) {
            send_to_player(world, f.char_id, status.clone());
        }
    }
}

/// `Player.deleteMe` → `notifyFriends(MODE_OFFLINE)`. Runs before despawn
/// (needs the leaver's components).
pub(crate) fn on_leave_world(world: &World, object_id: i32) {
    let Some(friends) = world.objects.get_component::<Friends>(&object_id) else {
        return;
    };
    let name = player_name_or_empty(world, object_id);
    let status = server_packets::friend_status(friend_status_mode::OFFLINE, &name, object_id);
    for f in &friends.0 {
        if f.char_id != object_id && is_online(world, f.char_id) {
            send_to_player(world, f.char_id, status.clone());
        }
    }
}

// ---------------------------------------------------------------------------
// Invite / answer
// ---------------------------------------------------------------------------

pub(crate) fn handle_request_friend_invite(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = cp::social::read_name(body) else {
        return;
    };

    // `FakePlayerData.isTalkable(_name)`: the request is shown sent (with
    // the name as typed) and fails ten seconds later.
    if crate::game_loop::npc::fake_player::talkable_name(world, &name).is_some() {
        use crate::game_loop::npc::fake_player;
        if requests::is_processing_request(world, player) {
            send_sm_to_player(
                world,
                player,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(name.clone())],
            );
        } else {
            send_sm_to_player(
                world,
                player,
                sm_ids::YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST,
                &[SmParam::Text(name.clone())],
            );
            fake_player::schedule_deny(world, player, fake_player::DenyKind::Friend, &name);
        }
        return;
    }
    let hidden = |oid| {
        world
            .objects
            .get_component::<data::model::components::player::AdminFlags>(&oid)
            .is_some_and(|f| f.hidden)
    };
    let Some(friend) = find_player_by_name(world, &name)
        .map(|(_, oid)| oid)
        .filter(|&oid| !hidden(oid))
    else {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_USER_WHO_REQUESTED_TO_BECOME_FRIENDS_IS_NOT_FOUND_IN_THE_GAME,
            &[],
        );
        return;
    };
    if friend == player {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_ADD_YOURSELF_TO_YOUR_OWN_FRIEND_LIST,
            &[],
        );
        return;
    }
    if world.olympiad.is_in_mode(player) || world.olympiad.is_in_mode(friend) {
        send_sm_to_player(
            world,
            player,
            sm_ids::A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS,
            &[],
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.on_event)
    {
        send_message(
            world,
            client_id,
            "You cannot request friendship while participating in an event.",
        );
        return;
    }
    // Java `RequestFriendInvite` checks **both** lists, in this order and
    // *before* the already-a-friend test, with deliberately different answers:
    // being blocked *by* the target is a literal line that does not name them,
    // while having blocked the target names them.
    if block_list::is_blocked(world, friend, player) {
        send_message(world, client_id, "You are in target's block list.");
        return;
    }
    if block_list::is_blocked(world, player, friend) {
        // `sm.addString(friend.getName())` — the stored name, not the typed one.
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_HAVE_BLOCKED_C1,
            &[SmParam::Text(player_name_or_empty(world, friend))],
        );
        return;
    }
    if world
        .objects
        .get_component::<Friends>(&player)
        .is_some_and(|fl| fl.0.iter().any(|f| f.char_id == friend))
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::THIS_PLAYER_IS_ALREADY_REGISTERED_ON_YOUR_FRIENDS_LIST,
            &[],
        );
        return;
    }
    if requests::is_processing_request(world, friend) {
        send_sm_to_player(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(name.clone())],
        );
        return;
    }

    requests::on_transaction_request(world, player, friend, TransactionKind::Friend);
    let requestor_name = player_name_or_empty(world, player);
    send_to_player(
        world,
        friend,
        server_packets::friend_add_request(&requestor_name),
    );
    send_sm_to_player(
        world,
        player,
        sm_ids::YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST,
        &[SmParam::Text(name)],
    );
}

pub(crate) fn handle_request_answer_friend_invite(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let response = cp::social::read_friend_answer(body).unwrap_or(0);

    let Some(requestor) = requests::requester_for(world, player, TransactionKind::Friend) else {
        return;
    };
    if requestor == player {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_ADD_YOURSELF_TO_YOUR_OWN_FRIEND_LIST,
            &[],
        );
        return;
    }
    let already = world
        .objects
        .get_component::<Friends>(&player)
        .is_some_and(|fl| fl.0.iter().any(|f| f.char_id == requestor))
        || world
            .objects
            .get_component::<Friends>(&requestor)
            .is_some_and(|fl| fl.0.iter().any(|f| f.char_id == player));
    if already {
        let name = player_name_or_empty(world, player);
        send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_ALREADY_ON_YOUR_FRIEND_LIST,
            &[SmParam::Text(name)],
        );
        return;
    }

    if response == 1 {
        add_friend_pair(world, requestor, player);
    } else {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST,
            &[],
        );
    }
    requests::clear_active_request(world, player);
    requests::on_transaction_response(world, requestor);
}

/// `RequestAnswerFriendInvite`'s accept: the DB pair, both lists, the
/// messages and the online entries.
fn add_friend_pair(world: &mut World, requestor: i32, player: i32) {
    let (Some(player_info), Some(requestor_info)) =
        (info_of(world, player), info_of(world, requestor))
    else {
        return;
    };
    let _ = world.db.send(db::DbCommand::InsertFriendPair {
        a: requestor,
        b: player,
    });
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&requestor) {
        fl.0.push(player_info.clone());
    }
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&player) {
        fl.0.push(requestor_info.clone());
    }

    send_sm_to_player(
        world,
        requestor,
        sm_ids::THAT_PERSON_HAS_BEEN_SUCCESSFULLY_ADDED_TO_YOUR_FRIEND_LIST,
        &[],
    );
    send_sm_to_player(
        world,
        requestor,
        sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST,
        &[SmParam::Text(player_info.name.clone())],
    );
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_HAS_JOINED_AS_A_FRIEND,
        &[SmParam::Text(requestor_info.name.clone())],
    );
    // Both sides' client lists learn the new (online) friend.
    send_to_player(
        world,
        player,
        server_packets::friend_add_request_result(1, &entry_of(world, &requestor_info)),
    );
    send_to_player(
        world,
        requestor,
        server_packets::friend_add_request_result(1, &entry_of(world, &player_info)),
    );
}

// ---------------------------------------------------------------------------
// Delete / list / message
// ---------------------------------------------------------------------------

pub(crate) fn handle_request_friend_del(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = cp::social::read_name(body) else {
        return;
    };

    // Java resolves the name through `CharInfoTable` (works offline); our
    // loaded snapshot carries every friend's name — not on the list and
    // unknown names answer the same SM 171.
    let friend = world
        .objects
        .get_component::<Friends>(&player)
        .and_then(|fl| {
            fl.0.iter()
                .find(|f| f.name.eq_ignore_ascii_case(&name))
                .cloned()
        });
    let Some(friend) = friend else {
        send_sm_to_player(
            world,
            player,
            sm_ids::C1_IS_NOT_ON_YOUR_FRIEND_LIST,
            &[SmParam::Text(name)],
        );
        return;
    };

    let _ = world.db.send(db::DbCommand::DeleteFriendPair {
        a: player,
        b: friend.char_id,
    });
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&player) {
        fl.0.retain(|f| f.char_id != friend.char_id);
    }
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_HAS_BEEN_DELETED_FROM_YOUR_FRIENDS_LIST,
        &[SmParam::Text(friend.name.clone())],
    );
    send_to_player(
        world,
        player,
        server_packets::friend_remove(&friend.name, 1),
    );

    // The (online) ex-friend's side updates too.
    if is_online(world, friend.char_id) {
        let player_name = player_name_or_empty(world, player);
        if let Some(fl) = world.objects.get_component_mut::<Friends>(&friend.char_id) {
            fl.0.retain(|f| f.char_id != player);
        }
        send_to_player(
            world,
            friend.char_id,
            server_packets::friend_remove(&player_name, 1),
        );
    }
    // `CharInfoTable.removeFriendMemo(player, id)`: the remover's memo on the
    // ex-friend goes too, so adding them back starts with an empty one.
    if let Some(memos) = world.objects.get_component_mut::<FriendMemos>(&player) {
        memos.0.remove(&friend.char_id);
    }
}

pub(crate) fn handle_request_friend_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(friends) = world.objects.get_component::<Friends>(&player).cloned() else {
        return;
    };
    send_sm_to_player(world, player, sm_ids::FRIENDS_LIST, &[]);
    for f in &friends.0 {
        let id = if is_online(world, f.char_id) {
            sm_ids::S1_CURRENTLY_ONLINE
        } else {
            sm_ids::S1_CURRENTLY_OFFLINE
        };
        send_sm_to_player(world, player, id, &[SmParam::Text(f.name.clone())]);
    }
    send_sm_to_player(world, player, sm_ids::EMPTY_3, &[]);
}

pub(crate) fn handle_request_send_friend_msg(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::social::RequestSendFriendMsg::read(body) else {
        return;
    };
    if pkt.message.is_empty() || pkt.message.chars().count() > 300 {
        return;
    }
    // The receiver must be online and have the *sender* on their list.
    let receiver = find_player_by_name(world, &pkt.receiver)
        .map(|(_, oid)| oid)
        .filter(|&oid| {
            world
                .objects
                .get_component::<Friends>(&oid)
                .is_some_and(|fl| fl.0.iter().any(|f| f.char_id == player))
        });
    let Some(receiver) = receiver else {
        send_sm_to_player(world, player, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    };
    let sender_name = player_name_or_empty(world, player);
    // Java `RequestSendFriendMsg` `Config.LOG_CHAT`: "PRIV_MSG [a to b] text".
    if world.cfg.general.log_chat {
        commons::audit::record(
            commons::audit::Category::Chat,
            serde_json::json!({
                "chat_type": "PRIV_MSG",
                "char_name": sender_name,
                "oid": player,
                "target": pkt.receiver,
                "text": pkt.message,
            }),
        );
    }
    send_to_player(
        world,
        receiver,
        server_packets::l2_friend_say(&sender_name, &pkt.receiver, &pkt.message),
    );
}

// ---------------------------------------------------------------------------
// Detail, memo and the extended list (R12)
// ---------------------------------------------------------------------------

/// `RequestExFriendListExtended`: the `FriendList` packet, when mail is on.
pub(crate) fn handle_request_ex_friend_list_extended(world: &mut World, client_id: u32) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(friends) = world.objects.get_component::<Friends>(&player) else {
        return;
    };
    let entries: Vec<FriendEntry> = friends.0.iter().map(|f| entry_of(world, f)).collect();
    send_to_player(world, player, server_packets::friend_list(&entries));
}

/// `RequestFriendDetailInfo` / `RequestBlockDetailInfo`: both answer the
/// same `ExFriendDetailInfo` for any character name.
pub(crate) fn handle_request_detail_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(name) = r.read_string() else {
        return;
    };
    send_detail(world, client_id, player, &name);
}

/// `RequestUpdateFriendMemo` / `RequestBlockMemo` (Java
/// `Player.updateFriendMemo` + the detail packet).
pub(crate) fn handle_request_update_memo(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(name), Some(memo)) = (r.read_string(), r.read_string()) else {
        return;
    };
    update_memo(world, player, &name, &memo);
    send_detail(world, client_id, player, &name);
}

/// Java `updateFriendMemo`: over 50 characters does nothing; otherwise the
/// row is updated and the memo cached. F124: the filter runs before the
/// write, so the stored memo is the one shown (Java stores the raw text and
/// filters only its cache).
fn update_memo(world: &mut World, player: i32, name: &str, memo: &str) {
    if memo.encode_utf16().count() > 50 {
        return;
    }
    let Some(friend_id) = crate::game_loop::mail::char_id_by_name(world, name) else {
        return;
    };
    let memo = FriendMemos::filter(memo);
    if let Some(memos) = world.objects.get_component_mut::<FriendMemos>(&player) {
        memos.0.insert(friend_id, memo.clone());
    }
    let _ = world.db.send(db::DbCommand::UpdateFriendMemo {
        char_id: player,
        friend_id,
        memo,
    });
}

fn memo_of(world: &World, owner: i32, other: i32) -> String {
    world
        .objects
        .get_component::<FriendMemos>(&owner)
        .and_then(|m| m.0.get(&other).cloned())
        .unwrap_or_default()
}

/// The clan half of the detail packet: id, crest, name, alliance.
fn clan_fields(world: &World, clan_id: i32) -> (i32, i32, String, i32, i32, String) {
    match world.clans.get(&clan_id) {
        Some(c) => (
            c.id,
            c.crest_id,
            c.name.clone(),
            c.ally_id,
            c.ally_crest_id,
            c.ally_name.clone(),
        ),
        None => (0, 0, String::new(), 0, 0, String::new()),
    }
}

/// `YYYY-MM-DD` → (month, day); Java's `Calendar.MONTH + 1` and
/// `DAY_OF_MONTH`.
fn month_day(date: &str) -> (u8, u8) {
    let mut parts = date
        .split('-')
        .skip(1)
        .map(|p| p.parse::<u8>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// Build and send `ExFriendDetailInfo`. A character in the world answers at
/// once; an offline one goes through the DB (`CharInfoTable`) and answers in
/// [`on_char_detail_loaded`]. An unknown name sends nothing (Java throws
/// building the packet).
fn send_detail(world: &mut World, client_id: u32, player: i32, name: &str) {
    let Some(char_id) = crate::game_loop::mail::char_id_by_name(world, name) else {
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&char_id) else {
        let _ = world.db.send(db::DbCommand::LoadCharDetail {
            client_id,
            name: name.to_string(),
            char_id,
        });
        return;
    };
    let (clan_id, clan_crest_id, clan_name, ally_id, ally_crest_id, ally_name) =
        clan_fields(world, p.clan_id);
    let (create_month, create_day) = month_day(&p.create_date);
    let detail = server_packets::FriendDetail {
        owner_id: player,
        name: name.to_string(),
        online: is_online(world, char_id),
        char_id,
        level: p.level,
        class_id: p.class_id,
        clan_id,
        clan_crest_id,
        clan_name,
        ally_id,
        ally_crest_id,
        ally_name,
        create_month,
        create_day,
        // F123: Java sends the wall clock truncated to an int here for a
        // character in the world; the delay since its last access is 0.
        last_access_delay: 0,
        memo: memo_of(world, player, char_id),
    };
    send_to_player(
        world,
        player,
        server_packets::ex_friend_detail_info(&detail),
    );
}

/// `DbEvent::CharDetailLoaded`: the offline half of [`send_detail`].
pub(crate) fn on_char_detail_loaded(
    world: &mut World,
    client_id: u32,
    name: String,
    detail: Option<db::CharDetailRow>,
) {
    let (Some(player), Some(row)) = (world.player_oid(client_id), detail) else {
        return;
    };
    let (clan_id, clan_crest_id, clan_name, ally_id, ally_crest_id, ally_name) =
        clan_fields(world, row.clan_id);
    let (create_month, create_day) = month_day(&row.create_date);
    let now = commons::util::now_millis();
    let detail = server_packets::FriendDetail {
        owner_id: player,
        name,
        online: false,
        char_id: row.char_id,
        level: row.level,
        class_id: row.class_id,
        clan_id,
        clan_crest_id,
        clan_name,
        ally_id,
        ally_crest_id,
        ally_name,
        create_month,
        create_day,
        last_access_delay: ((now - row.last_access) / 1000) as i32,
        memo: memo_of(world, player, row.char_id),
    };
    send_to_player(
        world,
        player,
        server_packets::ex_friend_detail_info(&detail),
    );
}
