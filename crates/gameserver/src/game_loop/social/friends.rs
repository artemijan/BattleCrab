//! Port of the friend system: `clientpackets/friend/*` (invite, answer,
//! delete, list, message) + the enter/leave-world notifications. Block list,
//! memos and `RequestExFriendListExtended` are out of scope
//! (PLAN_G10_SOCIAL.md §4).

use crate::db::FriendInfo;
use crate::game_loop::helpers::{
    client_for_player, player_name_or_empty, send_message, send_sm_to_player, send_to_player,
};
use crate::game_loop::social::chat::block_list;
use crate::model::Player;
use crate::model::components::social::{Friends, PendingRequest, RequestKind};
use crate::network::client_packets as cp;
use crate::network::server_packets::{self, FriendEntry, SmParam, friend_status_mode, sm_ids};
use crate::world::World;

use crate::game_loop::party::{
    REQUEST_TIMEOUT_TICKS, clear_linked_request, find_player_by_name, install_request,
};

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

/// `RequestExFriendListExtended` (0xD0:0x87): the 0x58 `FriendList`, with
/// `AllowMail` on.
pub(crate) fn handle_friend_list_extended(world: &mut World, client_id: u32) {
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(friends) = world.objects.get_component::<Friends>(&oid) else {
        return;
    };
    let entries: Vec<FriendEntry> = friends.0.iter().map(|f| entry_of(world, f)).collect();
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        server_packets::friend_list(&entries),
    );
}

// ---------------------------------------------------------------------------
// The friend card (`ExFriendDetailInfo`) and its memo
// ---------------------------------------------------------------------------
//
// Java reads `CharInfoTable`, which answers a stored character from its
// caches or the database on the spot. Here the card waits on one
// `LoadFriendDetail` read of the friend's row and memo row; the memo cache
// (`World.friend_memos`, Java's `_memos`) is consulted first, as Java does,
// so a memo set on someone who is no friend (an `UPDATE` of no row) still
// shows from the cache until a restart. An unknown name's card is never
// sent: Java's creation date is `null` there and the write throws.

/// `RequestFriendDetailInfo` (0xD0:0x97): `name`.
pub(crate) fn handle_friend_detail_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = commons::network::PacketReader::new(body).read_string() else {
        return;
    };
    request_friend_detail(world, client_id, name, false);
}

/// `RequestBlockDetailInfo` (0xD0:0x129): `name`. The same card as a
/// friend's (`ExBlockDetailInfo` writes `EX_FRIEND_DETAIL_INFO`), with the
/// last access where the friend's card has -1.
pub(crate) fn handle_block_detail_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = commons::network::PacketReader::new(body).read_string() else {
        return;
    };
    request_friend_detail(world, client_id, name, true);
}

fn request_friend_detail(world: &mut World, client_id: u32, name: String, block: bool) {
    let Some(owner_id) = world.player_oid(client_id) else {
        return;
    };
    let friend_id = crate::game_loop::social::chat::player_by_name(world, &name)
        .or_else(|| crate::game_loop::mail::char_id_by_name(world, &name))
        .unwrap_or(-1);
    let _ = world.db.send(crate::db::DbCommand::LoadFriendDetail {
        client_id,
        owner_id,
        friend_id,
        name,
        block,
    });
}

/// `RequestUpdateFriendMemo` / `RequestBlockMemo`: `name`, `memo`. Over 50
/// units nothing is stored, but the card is still sent.
pub(crate) fn handle_update_friend_memo(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(name), Some(memo)) = (r.read_string(), r.read_string()) else {
        return;
    };
    let Some(owner_id) = world.player_oid(client_id) else {
        return;
    };
    if memo.encode_utf16().count() <= 50 {
        let friend_id = crate::game_loop::mail::char_id_by_name(world, &name).unwrap_or(-1);
        let _ = world.db.send(crate::db::DbCommand::UpdateFriendMemo {
            owner_id,
            friend_id,
            memo: memo.clone(),
        });
        set_friend_memo(world, owner_id, friend_id, &memo);
    }
    request_friend_detail(world, client_id, name, false);
}

/// `CharInfoTable.setFriendMemo`: a memo naming both "action" and "bypass"
/// is cached empty, any other with its tags stripped.
fn set_friend_memo(world: &mut World, owner_id: i32, friend_id: i32, memo: &str) {
    static TAGS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new("<.*?>").expect("tag pattern"));
    let lower = memo.to_lowercase();
    let text = if lower.contains("action") && lower.contains("bypass") {
        String::new()
    } else {
        TAGS.replace_all(memo, "").into_owned()
    };
    world
        .friend_memos
        .entry(owner_id)
        .or_default()
        .insert(friend_id, text);
}

/// `CharInfoTable.getFriendMemo`: the cached memo, else the row's (cached,
/// `NULL` as ""), else "" cached for next time.
fn friend_memo(
    world: &mut World,
    owner_id: i32,
    friend_id: i32,
    row: Option<Option<String>>,
) -> String {
    let memos = world.friend_memos.entry(owner_id).or_default();
    if let Some(m) = memos.get(&friend_id) {
        return m.clone();
    }
    let memo = row.flatten().unwrap_or_default();
    memos.insert(friend_id, memo.clone());
    memo
}

/// `createDate`'s month and day from `YYYY-MM-DD`.
fn month_day(date: &str) -> Option<(u8, u8)> {
    let mut parts = date.split('-').skip(1);
    Some((
        parts.next()?.parse().ok()?,
        parts.next()?.get(..2)?.parse().ok()?,
    ))
}

/// The rest of `new ExFriendDetailInfo(player, name)` (or, with `block`,
/// `ExBlockDetailInfo`) once the read answers.
///
/// The block card's last access, as Java computes it: for a player in the
/// world, 0 when the requester blocks them (or refuses all messages), else
/// the epoch millis cast to `int` (a wrapped value). For a stored
/// character, the seconds since its `lastAccess`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_friend_detail_loaded(
    world: &mut World,
    client_id: u32,
    friend_id: i32,
    name: String,
    row: Option<crate::db::FriendDetailRow>,
    memo_row: Option<Option<String>>,
    block: bool,
) {
    let Some(owner_id) = world.player_oid(client_id) else {
        return;
    };
    let clan_view = |world: &World, clan_id: i32| {
        world.clans.get(&clan_id).map_or_else(
            || (0, 0, String::new(), 0, 0, String::new()),
            |c| {
                (
                    c.id,
                    c.crest_id,
                    c.name.clone(),
                    c.ally_id,
                    c.ally_crest_id,
                    c.ally_name.clone(),
                )
            },
        )
    };
    let live = crate::game_loop::social::chat::player_by_name(world, &name).and_then(|oid| {
        let p = world.objects.get_component::<Player>(&oid)?;
        // `isOnlineInt() == 1`: a client, not detached or restored offline.
        let online = client_for_player(world, oid).is_some()
            && !world.offline_traders.contains_key(&oid)
            && p.offline_play.is_none();
        let last_access =
            if crate::game_loop::social::chat::block_list::is_blocked(world, owner_id, oid) {
                0
            } else {
                world.now_millis() as i32
            };
        Some((
            oid,
            p.level,
            p.class_id,
            p.clan_id,
            p.create_date.clone(),
            online,
            last_access,
        ))
    });
    let (friend_id, level, class_id, clan_id, create_date, online, last_access) = match live {
        Some(l) => l,
        None => {
            let Some(r) = row else {
                return;
            };
            let delay = ((world.now_millis() - r.last_access) / 1000) as i32;
            (
                friend_id,
                r.level,
                r.class_id,
                r.clan_id,
                r.create_date,
                false,
                delay,
            )
        }
    };
    let Some(created) = month_day(&create_date) else {
        return;
    };
    let (clan_id, clan_crest_id, clan_name, ally_id, ally_crest_id, ally_name) =
        clan_view(world, clan_id);
    let memo = friend_memo(world, owner_id, friend_id, memo_row);
    let pkt = server_packets::ex_friend_detail_info(&server_packets::FriendDetail {
        owner_id,
        name,
        online,
        friend_id,
        level,
        class_id,
        clan_id,
        clan_crest_id,
        clan_name,
        ally_id,
        ally_crest_id,
        ally_name,
        created,
        last_access: if block { last_access } else { -1 },
        memo,
    });
    crate::game_loop::helpers::send_to_client(world, client_id, pkt);
}

// ---------------------------------------------------------------------------
// Enter / leave world notifications
// ---------------------------------------------------------------------------

/// EnterWorld's friend block, run *after* the player spawned: SM 503 "your
/// friend just logged in" + `FriendStatus(ONLINE)` to each online friend.
pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    let Some(friends) = world.objects.get_component::<Friends>(&object_id) else {
        return;
    };
    let name = player_name_or_empty(world, object_id);
    let sm = server_packets::system_message_with(
        sm_ids::YOUR_FRIEND_S1_JUST_LOGGED_IN,
        &[SmParam::Text(name.clone())],
    );
    let status = server_packets::friend_status(friend_status_mode::ONLINE, &name, 0);
    for f in &friends.0 {
        if is_online(world, f.char_id) {
            send_to_player(world, f.char_id, sm.clone());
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

    // A talkable fake player: asked, and the add fails 10 s later. Java
    // names it as typed, not by its proper name.
    if crate::game_loop::npc::fake_player::talkable_name(world, &name).is_some() {
        use crate::game_loop::npc::fake_player;
        if fake_player::is_processing_request(world, player) {
            send_sm_to_player(
                world,
                player,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(name)],
            );
        } else {
            send_sm_to_player(
                world,
                player,
                sm_ids::YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST,
                &[SmParam::Text(name)],
            );
            fake_player::block_request_and_deny(
                world,
                player,
                crate::model::components::social::FakePlayerRequest::Friend,
            );
        }
        return;
    }

    let found = find_player_by_name(world, &name)
        .filter(|&(_, friend)| !crate::game_loop::space::visibility::is_hidden(world, friend));
    let Some((_, friend)) = found else {
        send_sm_to_player(world, player, sm_ids::FRIEND_INVITE_TARGET_NOT_FOUND, &[]);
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
    if crate::game_loop::olympiad::in_match(world, player)
        || crate::game_loop::olympiad::in_match(world, friend)
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::A_USER_CURRENTLY_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_SEND_PARTY_AND_FRIEND_INVITATIONS,
            &[],
        );
        return;
    }
    if crate::game_loop::events::arena::is_on_event(world, player) {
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
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_HAVE_BLOCKED_C1,
            &[SmParam::Text(name.clone())],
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
    if world.objects.has_component::<PendingRequest>(&friend)
        || world.objects.has_component::<PendingRequest>(&player)
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(name.clone())],
        );
        return;
    }

    if crate::game_loop::character::client_settings::refuses_friend_invite(world, friend, player) {
        send_sm_to_player(
            world,
            player,
            sm_ids::PREFERENCES_IS_CONFIGURED_TO_REFUSE_FRIEND_REQUESTS_AND_THE_FRIEND_INVITATION_OF_C1_IS_AUTOMATICALLY_REJECTED,
            &[SmParam::PlayerName(player_name_or_empty(world, friend))],
        );
        return;
    }

    install_request(
        world,
        player,
        friend,
        RequestKind::FriendInvite,
        REQUEST_TIMEOUT_TICKS,
    );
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

    let Some(req) = world
        .objects
        .get_component::<PendingRequest>(&player)
        .copied()
    else {
        return;
    };
    let (RequestKind::FriendInvite, true) = (req.kind, req.answerer) else {
        return;
    };
    clear_linked_request(world, player);
    let requestor = req.other;

    if !is_online(world, requestor) {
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

    if response != 1 {
        send_sm_to_player(
            world,
            requestor,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND,
            &[],
        );
        return;
    }

    let (Some(player_info), Some(requestor_info)) =
        (info_of(world, player), info_of(world, requestor))
    else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::InsertFriendPair {
        a: requestor,
        b: player,
    });
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&requestor) {
        fl.0.push(player_info.clone());
    }
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&player) {
        fl.0.push(requestor_info.clone());
    }

    send_sm_to_player(world, requestor, sm_ids::FRIEND_ADDED_SUCCESSFULLY, &[]);
    send_sm_to_player(
        world,
        requestor,
        sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST,
        &[SmParam::Text(player_info.name.clone())],
    );
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_FRIENDS_LIST_2,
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

    let _ = world.db.send(crate::db::DbCommand::DeleteFriendPair {
        a: player,
        b: friend.char_id,
    });
    if let Some(fl) = world.objects.get_component_mut::<Friends>(&player) {
        fl.0.retain(|f| f.char_id != friend.char_id);
    }
    // `CharInfoTable.removeFriendMemo`.
    if let Some(memos) = world.friend_memos.get_mut(&player) {
        memos.remove(&friend.char_id);
    }
    send_sm_to_player(
        world,
        player,
        sm_ids::S1_HAS_BEEN_REMOVED_FROM_YOUR_FRIENDS_LIST_2,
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
}

pub(crate) fn handle_request_friend_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(friends) = world.objects.get_component::<Friends>(&player).cloned() else {
        return;
    };
    send_sm_to_player(world, player, sm_ids::FRIENDS_LIST_HEADER, &[]);
    for f in &friends.0 {
        let id = if is_online(world, f.char_id) {
            sm_ids::S1_CURRENTLY_ONLINE
        } else {
            sm_ids::S1_CURRENTLY_OFFLINE
        };
        send_sm_to_player(world, player, id, &[SmParam::Text(f.name.clone())]);
    }
    send_sm_to_player(world, player, sm_ids::FRIENDS_LIST_FOOTER, &[]);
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
    send_to_player(
        world,
        receiver,
        server_packets::l2_friend_say(&sender_name, &pkt.receiver, &pkt.message),
    );
}
