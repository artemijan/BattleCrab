//! Party matching rooms (G30) — port of the Java client packets
//! `RequestPartyMatchConfig` (0x7F), `RequestPartyMatchList` (0x80),
//! `RequestPartyMatchDetail` (0x81), `RequestOustFromPartyRoom` (ex 0x09),
//! `RequestDismissPartyRoom` (ex 0x0A), `RequestWithdrawPartyRoom` (ex 0x0B),
//! `RequestExitPartyMatchingWaitingRoom` (ex 0x25),
//! `RequestAskJoinPartyRoom` (ex 0x2F), `AnswerJoinPartyRoom` (ex 0x30) and
//! `RequestListPartyMatchingWaitingRoom` (ex 0x31), against
//! `model/matching/PartyMatchingRoom` + `MatchingRoomManager`.
//!
//! State lives in [`crate::model::matching_room`] on `World`; a player's
//! membership is derived from the room registry rather than mirrored on the
//! player (Java's `Player._matchingRoom`), so the two can never disagree.

use crate::game_loop::helpers::{
    get_others_in_matching_room, send_sm_to_player as send_sm, send_to_player as send,
};
use crate::model::components;
// Called on every room membership change, because Java's
// `broadcastUserInfo(UserInfoType.CLAN)` carries the `isInMatchingRoom` flag in
// the CLAN block.
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::player_name_or_empty;
use crate::model::Player;

use crate::model::matching_room::{MatchingMemberType, RoomKind, RoomLevelFilter};
use crate::network::client_packets as cp;
use crate::network::server_packets::{
    self, ROOMS_PER_PAGE, RoomListView, RoomMemberView, SmParam, WaitingPlayerView, sm_ids,
};
use crate::world::World;

// ---------------------------------------------------------------------------
// Small lookups
// ---------------------------------------------------------------------------

/// `MapRegionManager.getBBs(player)` — the community-board region a player is
/// standing in, which is the "location" rooms are filtered by.
pub(crate) fn location_of(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<components::space::Position>(&object_id)
        .map_or(0, |p| world.data.map_region.bbs_at(p.x, p.y))
}

fn level_of(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.level)
}

/// `PartyMatchingRoom.getMemberType` — a member is a `PARTY_MEMBER` only when
/// they share the *leader's* party; otherwise they are just parked in the room.
fn member_type(world: &World, room_id: i32, object_id: i32) -> MatchingMemberType {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return MatchingMemberType::WaitingPlayer;
    };
    if room.is_leader(object_id) {
        return MatchingMemberType::PartyLeader;
    }
    let party_of = |oid: i32| {
        world
            .objects
            .get_component::<components::social::PartyRef>(&oid)
            .map(|components::social::PartyRef(id)| *id)
    };
    match (party_of(room.leader), party_of(object_id)) {
        (Some(a), Some(b)) if a == b => MatchingMemberType::PartyMember,
        _ => MatchingMemberType::WaitingPlayer,
    }
}

/// `getAllInstanceTimes` as the packets write it: (template id, seconds left).
fn instance_times(world: &World, oid: i32) -> Vec<(i32, i32)> {
    let now = commons::util::now_millis();
    crate::game_loop::space::instances::live_instance_times(world, oid)
        .into_iter()
        .map(|(id, time)| (id, ((time - now) / 1000) as i32))
        .collect()
}

fn member_views(world: &World, room_id: i32) -> Vec<RoomMemberView> {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return Vec::new();
    };
    room.all_members()
        .into_iter()
        .filter_map(|oid| {
            let p = world.objects.get_component::<Player>(&oid)?;
            Some(RoomMemberView {
                object_id: oid,
                name: p.name.clone(),
                class_id: p.class_id,
                level: p.level,
                location: location_of(world, oid),
                member_type: member_type(world, room_id, oid).id(),
                instance_times: instance_times(world, oid),
            })
        })
        .collect()
}

fn room_info_packet(world: &World, room_id: i32) -> Option<Vec<u8>> {
    let room = world.matching_rooms.get(room_id)?;
    Some(server_packets::party_room_info(
        room.id,
        room.max_members,
        room.min_level,
        room.max_level,
        room.loot,
        location_of(world, room.leader),
        &room.title,
    ))
}

fn broadcast_room_info(world: &World, room_id: i32) {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return;
    };
    if let Some(pkt) = room_info_packet(world, room_id) {
        for oid in room.all_members() {
            send(world, oid, pkt.clone());
        }
    }
}

/// Maintain the [`InMatchingRoom`] display mirror. The registry stays the
/// authority; this is the only writer (shared with the MPCC room flows).
pub(crate) fn set_in_room_flag(world: &mut World, object_id: i32, in_room: bool) {
    if in_room {
        world
            .objects
            .add_components(&object_id, components::social::InMatchingRoom);
    } else {
        world
            .objects
            .remove_component::<components::social::InMatchingRoom>(&object_id);
    }
}

// ---------------------------------------------------------------------------
// 0x7F RequestPartyMatchConfig — open the board / register as looking-for-party
// ---------------------------------------------------------------------------

pub(crate) fn handle_request_party_match_config(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestPartyMatchConfig::read(body) else {
        return;
    };

    // Command-channel branch (Java `RequestPartyMatchConfig` lines 44-70): the
    // CC leader opening the matching UI creates his MPCC room (once); any
    // other member of a channelled party is refused the screen.
    if let Some(party_id) = world
        .objects
        .get_component::<components::social::PartyRef>(&player)
        .map(|r| r.0)
        && let Some(cc_id) =
            crate::game_loop::party::command_channel::cc_id_of_party(world, party_id)
    {
        let is_cc_leader = world
            .command_channels
            .get(&cc_id)
            .is_some_and(|cc| cc.is_leader(player));
        if is_cc_leader {
            if world.matching_rooms.room_id_of(player).is_none() {
                crate::game_loop::party::command_channel::create_cc_room(world, player, party_id);
            }
        } else {
            send_sm(
                    world,
                    player,
                    sm_ids::THE_COMMAND_CHANNEL_AFFILIATED_PARTY_S_PARTY_MEMBER_CANNOT_USE_THE_MATCHING_SCREEN,
                    &[],
                );
        }
        return;
    }

    // Java: a party *member* may not browse — only an unpartied player or the
    // party leader.
    let in_party_but_not_leader = world
        .objects
        .get_component::<components::social::PartyRef>(&player)
        .and_then(|components::social::PartyRef(id)| world.parties.get(id))
        .is_some_and(|p| !p.is_leader(player));
    if in_party_but_not_leader {
        send_sm(
            world,
            player,
            sm_ids::THE_LIST_OF_PARTY_ROOMS_CAN_ONLY_BE_VIEWED_BY_A_PERSON_WHO_IS_NOT_PART_OF_A_PARTY,
            &[],
        );
        return;
    }

    world.matching_rooms.add_to_waiting_list(player);
    send_room_list(
        world,
        player,
        RoomLevelFilter::from_wire(pkt.level_filter),
        pkt.location,
        pkt.page,
    );
}

/// `ListPartyWaiting` for one requester, with Java's 64-per-page window.
fn send_room_list(world: &World, player: i32, filter: RoomLevelFilter, location: i32, page: i32) {
    let level = level_of(world, player);
    let ids = world
        .matching_rooms
        .find_rooms(location, filter, level, |leader| location_of(world, leader));
    let total = ids.len();
    let start = (page.max(1) as usize - 1) * ROOMS_PER_PAGE;
    let rows: Vec<RoomListView> = ids
        .into_iter()
        .skip(start)
        .take(ROOMS_PER_PAGE)
        .filter_map(|id| {
            let room = world.matching_rooms.get(id)?;
            Some(RoomListView {
                id: room.id,
                title: room.title.clone(),
                location: location_of(world, room.leader),
                min_level: room.min_level,
                max_level: room.max_level,
                max_members: room.max_members,
                leader_name: player_name_or_empty(world, room.leader),
                members: room
                    .all_members()
                    .into_iter()
                    .filter_map(|oid| {
                        let p = world.objects.get_component::<Player>(&oid)?;
                        Some((p.class_id, p.name.clone()))
                    })
                    .collect(),
            })
        })
        .collect();
    send(
        world,
        player,
        server_packets::list_party_waiting(
            total,
            &rows,
            world.party_count,
            world.party_member_count,
        ),
    );
}

// ---------------------------------------------------------------------------
// 0x80 RequestPartyMatchList — create a room, or edit the one you lead
// ---------------------------------------------------------------------------

pub(crate) fn handle_request_party_match_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestPartyMatchList::read(body) else {
        return;
    };
    let existing = world.matching_rooms.room_id_of(player);

    match existing {
        // Create. Java only creates when `roomId <= 0`; when `roomId > 0` and
        // the player has no room it dereferences null, so the port just drops
        // the packet.
        None if pkt.room_id <= 0 => {
            let room_id = world.matching_rooms.create_room(
                RoomKind::Party,
                pkt.title.clone(),
                pkt.loot_type,
                pkt.min_level,
                pkt.max_level,
                pkt.max_members,
                player,
            );
            // The constructor's `addMember(leader)`: off the waiting list, the
            // room window (`notifyNewMember`), the UserInfo.
            world.matching_rooms.remove_from_waiting_list(player);
            if let Some(info) = room_info_packet(world, room_id) {
                send(world, player, info);
            }
            let views = member_views(world, room_id);
            send(
                world,
                player,
                server_packets::ex_party_room_member(
                    member_type(world, room_id, player).id(),
                    &views,
                ),
            );
            set_in_room_flag(world, player, true);
            broadcast_user_info(world, player);
            let leader_name = crate::game_loop::helpers::player_name_or_empty(world, player);
            let title = world
                .matching_rooms
                .get(room_id)
                .map_or_else(String::new, |r| r.title.clone());
            // `onRoomCreation`: the UserInfo again, the room list, the SM;
            // then the history.
            broadcast_user_info(world, player);
            send_room_list(world, player, RoomLevelFilter::All, -1, 1);
            send_sm(world, player, sm_ids::YOU_HAVE_CREATED_A_PARTY_ROOM, &[]);
            world.matching_rooms.add_room_history(title, leader_name);
        }
        None => {}
        // Edit — leader only, and only their own (party) room id; MPCC rooms
        // are edited through `RequestExManageMpccRoom`.
        Some(room_id) => {
            let is_leader = world
                .matching_rooms
                .get(room_id)
                .is_some_and(|r| r.kind == RoomKind::Party && r.is_leader(player));
            if room_id != pkt.room_id || !is_leader {
                return;
            }
            if let Some(room) = world.matching_rooms.get_mut(room_id) {
                room.loot = pkt.loot_type;
                room.min_level = pkt.min_level;
                room.max_level = pkt.max_level;
                room.max_members = pkt.max_members;
                room.title = pkt.title.clone();
            }
            broadcast_room_info(world, room_id);
        }
    }
}

// ---------------------------------------------------------------------------
// ex 0x25 RequestExitPartyMatchingWaitingRoom
// ---------------------------------------------------------------------------

pub(crate) fn handle_exit_waiting_room(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    world.matching_rooms.remove_from_waiting_list(player);
}

// ---------------------------------------------------------------------------
// ex 0x31 RequestListPartyMatchingWaitingRoom
// ---------------------------------------------------------------------------

pub(crate) fn handle_list_waiting_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestListPartyMatchingWaitingRoom::read(body) else {
        return;
    };

    let query = pkt.query.unwrap_or_default();
    let matches: Vec<i32> = world
        .matching_rooms
        .waiting_list()
        .iter()
        .copied()
        .filter(|oid| {
            let Some(p) = world.objects.get_component::<Player>(oid) else {
                return false;
            };
            p.level >= pkt.min_level
                && p.level <= pkt.max_level
                && (pkt.class_ids.is_empty() || pkt.class_ids.contains(&p.class_id))
                // Java lowercases the *name* but not the query it compares
                // against, so a query with a capital never matches.
                && (query.is_empty() || p.name.to_lowercase().contains(&query))
        })
        .collect();

    let total = matches.len();
    let start = (pkt.page.max(1) as usize - 1) * ROOMS_PER_PAGE;
    let rows: Vec<WaitingPlayerView> = matches
        .into_iter()
        .skip(start)
        .take(ROOMS_PER_PAGE)
        .filter_map(|oid| {
            let p = world.objects.get_component::<Player>(&oid)?;
            Some(WaitingPlayerView {
                name: p.name.clone(),
                class_id: p.class_id,
                level: p.level,
                instance_template_id: crate::game_loop::space::instances::allowed_instance_template(
                    world, oid,
                ),
                instance_times: instance_times(world, oid),
            })
        })
        .collect();
    send(
        world,
        player,
        server_packets::ex_list_party_matching_waiting_room(total, &rows),
    );
}

// ---------------------------------------------------------------------------
// Membership — the shared add/remove/disband core
// ---------------------------------------------------------------------------

/// Java `MatchingRoom.addMember` — dispatches on the room kind, so the
/// type-agnostic hooks (party-invite pull-in, etc.) notify with the right
/// packet family.
fn add_member(world: &mut World, room_id: i32, player: i32) -> bool {
    if world
        .matching_rooms
        .get(room_id)
        .is_some_and(|r| r.kind == RoomKind::CommandChannel)
    {
        return crate::game_loop::party::command_channel::cc_room_add_member(
            world, room_id, player,
        );
    }
    add_member_party(world, room_id, player)
}

/// Java `MatchingRoom.deleteMember` — same kind dispatch as [`add_member`].
fn remove_member(world: &mut World, room_id: i32, player: i32, kicked: bool) {
    if world
        .matching_rooms
        .get(room_id)
        .is_some_and(|r| r.kind == RoomKind::CommandChannel)
    {
        crate::game_loop::party::command_channel::cc_room_remove_member(
            world, room_id, player, kicked,
        );
        return;
    }
    remove_member_party(world, room_id, player, kicked);
}

/// Java `PartyMatchingRoom.notifyNewMember` (the party flavor).
/// Returns false when the room's level band or capacity refuses the joiner
/// (the joiner is told, nothing else happens).
fn add_member_party(world: &mut World, room_id: i32, player: i32) -> bool {
    let level = level_of(world, player);
    let accepted = world
        .matching_rooms
        .get(room_id)
        .is_some_and(|r| r.accepts(level));
    if !accepted {
        send_sm(
            world,
            player,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM,
            &[],
        );
        return false;
    }
    let Some(room) = world.matching_rooms.get_mut(room_id) else {
        return false;
    };
    room.members.push(player);
    world.matching_rooms.remove_from_waiting_list(player);
    set_in_room_flag(world, player, true);
    broadcast_user_info(world, player);

    // Everyone already in the room learns about the newcomer...
    let name = player_name_or_empty(world, player);
    let others: Vec<i32> = get_others_in_matching_room(world, room_id, player);
    let views = member_views(world, room_id);
    for oid in others {
        let pkt =
            server_packets::ex_party_room_member(member_type(world, room_id, oid).id(), &views);
        send(world, oid, pkt);
        send_sm(
            world,
            oid,
            sm_ids::C1_HAS_ENTERED_THE_PARTY_ROOM,
            &[SmParam::Text(name.clone())],
        );
    }
    // ...and the newcomer gets the room window.
    if let Some(info) = room_info_packet(world, room_id) {
        send(world, player, info);
    }
    let pkt =
        server_packets::ex_party_room_member(member_type(world, room_id, player).id(), &views);
    send(world, player, pkt);
    true
}

/// Java `PartyMatchingRoom.notifyRemovedMember` (the party flavor). `kicked`
/// selects the ousted-vs-left message pair.
fn remove_member_party(world: &mut World, room_id: i32, player: i32, kicked: bool) {
    let Some((_, room_deleted)) = world.matching_rooms.remove_member(room_id, player) else {
        return;
    };
    set_in_room_flag(world, player, false);
    broadcast_user_info(world, player);
    // Leaving a room puts you back on the looking-for-party list.
    world.matching_rooms.add_to_waiting_list(player);

    if !room_deleted {
        let name = player_name_or_empty(world, player);
        let members: Vec<i32> = world
            .matching_rooms
            .get(room_id)
            .map(|r| r.all_members())
            .unwrap_or_default();
        let views = member_views(world, room_id);
        let info = room_info_packet(world, room_id);
        // `new ExPartyRoomMember(player, this)`: every copy is headed by the
        // removed player's type.
        let pkt =
            server_packets::ex_party_room_member(member_type(world, room_id, player).id(), &views);
        for oid in members {
            if let Some(info) = info.clone() {
                send(world, oid, info);
            }
            send(world, oid, pkt.clone());
            send_sm(
                world,
                oid,
                if kicked {
                    sm_ids::C1_HAS_BEEN_KICKED_FROM_THE_PARTY_ROOM
                } else {
                    sm_ids::C1_HAS_LEFT_THE_PARTY_ROOM
                },
                &[SmParam::Text(name.clone())],
            );
            // Java sends this on every removal, the leader changed or not.
            send_sm(
                world,
                oid,
                sm_ids::THE_LEADER_OF_THE_PARTY_ROOM_HAS_CHANGED,
                &[],
            );
        }
    }

    send_sm(
        world,
        player,
        if kicked {
            sm_ids::YOU_HAVE_BEEN_OUSTED_FROM_THE_PARTY_ROOM
        } else {
            sm_ids::YOU_HAVE_EXITED_THE_PARTY_ROOM
        },
        &[],
    );
    send(world, player, server_packets::ex_close_party_room());
}

/// Java `PartyMatchingRoom.disbandRoom`.
fn disband(world: &mut World, room_id: i32) {
    let Some(room) = world.matching_rooms.remove_room(room_id) else {
        return;
    };
    for oid in room.all_members() {
        send_sm(world, oid, sm_ids::THE_PARTY_ROOM_HAS_BEEN_DISBANDED, &[]);
        send(world, oid, server_packets::ex_close_party_room());
        set_in_room_flag(world, oid, false);
        broadcast_user_info(world, oid);
        world.matching_rooms.add_to_waiting_list(oid);
    }
}

// ---------------------------------------------------------------------------
// 0x81 RequestPartyMatchDetail — join a room
// ---------------------------------------------------------------------------

pub(crate) fn handle_request_party_match_detail(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestPartyMatchDetail::read(body) else {
        return;
    };
    if world.matching_rooms.room_id_of(player).is_some() {
        return;
    }
    let room_id = if pkt.room_id > 0 {
        // Only party rooms are joinable through the party window (the CC
        // browser joins via `RequestExJoinMpccRoom`).
        world
            .matching_rooms
            .get(pkt.room_id)
            .filter(|r| r.kind == RoomKind::Party)
            .map(|r| r.id)
    } else {
        world
            .matching_rooms
            .find_room_at(pkt.location, pkt.level, |leader| location_of(world, leader))
    };
    if let Some(room_id) = room_id {
        add_member(world, room_id, player);
    }
}

// ---------------------------------------------------------------------------
// ex 0x09 RequestOustFromPartyRoom — the leader kicks a member
// ---------------------------------------------------------------------------

pub(crate) fn handle_oust_from_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(target) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    if target == player {
        return;
    }
    let Some(room_id) = world.matching_rooms.room_id_of(player) else {
        return;
    };
    if !world
        .matching_rooms
        .get(room_id)
        .is_some_and(|r| r.kind == RoomKind::Party && r.is_leader(player) && r.contains(target))
    {
        return;
    }

    // "You cannot dismiss a party member by force" — a room leader may not
    // kick someone who is in his own *party*; that has to go through the party
    // UI. (Java reads `player.getParty()` twice here, so the rule never fires.)
    let party_of = |w: &World, oid: i32| {
        w.objects
            .get_component::<components::social::PartyRef>(&oid)
            .map(|components::social::PartyRef(id)| *id)
    };
    if let (Some(a), Some(b)) = (party_of(world, player), party_of(world, target))
        && a == b
    {
        send_sm(
            world,
            player,
            sm_ids::YOU_CANNOT_DISMISS_A_PARTY_MEMBER_BY_FORCE,
            &[],
        );
        return;
    }
    remove_member(world, room_id, target, true);
}

// ---------------------------------------------------------------------------
// ex 0x0A RequestDismissPartyRoom — the leader disbands
// ---------------------------------------------------------------------------

pub(crate) fn handle_dismiss_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    // Body is `(roomId, unused)` — Java reads and discards the second int.
    let Some(room_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    if world
        .matching_rooms
        .get(room_id)
        .is_some_and(|r| r.kind == RoomKind::Party && r.is_leader(player))
    {
        disband(world, room_id);
    }
}

// ---------------------------------------------------------------------------
// ex 0x0B RequestWithdrawPartyRoom — leave the room you are in
// ---------------------------------------------------------------------------

pub(crate) fn handle_withdraw_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(packet_room) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(room_id) = world.matching_rooms.room_id_of(player) else {
        return;
    };
    if room_id != packet_room
        || !world
            .matching_rooms
            .get(room_id)
            .is_some_and(|r| r.kind == RoomKind::Party)
    {
        return;
    }
    remove_member(world, room_id, player, false);
}

// ---------------------------------------------------------------------------
// ex 0x2F / ex 0x30 — invite a player to the room, and their answer
// ---------------------------------------------------------------------------

pub(crate) fn handle_ask_join_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = commons::network::PacketReader::new(body).read_string() else {
        return;
    };
    // Java dereferences `getMatchingRoom()` inside the packet ctor without
    // checking it — an inviter with no room NPEs there.
    let Some(room_id) = world.matching_rooms.room_id_of(player) else {
        return;
    };

    let Some((_, target)) = crate::game_loop::party::find_player_by_name(world, &name) else {
        send_sm(world, player, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    };
    if target == player {
        return;
    }
    if world
        .objects
        .has_component::<components::social::PendingRequest>(&target)
    {
        send_sm(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(name.clone())],
        );
        return;
    }

    crate::game_loop::party::install_request(
        world,
        player,
        target,
        components::social::RequestKind::PartyRoomInvite { room_id },
        crate::game_loop::party::REQUEST_TIMEOUT_TICKS,
    );
    let inviter = player_name_or_empty(world, player);
    let title = world
        .matching_rooms
        .get(room_id)
        .map_or_else(String::new, |r| r.title.clone());
    send(
        world,
        target,
        server_packets::ex_ask_join_party_room(&inviter, &title),
    );
}

pub(crate) fn handle_answer_join_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(answer) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };

    // Clearing first means every path below leaves both sides free — Java has
    // an early return that strands `_activeRequester` set forever.
    let Some(req) = crate::game_loop::party::clear_linked_request(world, player) else {
        send_sm(world, player, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    };
    let components::social::RequestKind::PartyRoomInvite { room_id } = req.kind else {
        return;
    };
    if answer != 1 {
        send_sm(
            world,
            req.other,
            sm_ids::THE_RECIPIENT_OF_YOUR_INVITATION_DID_NOT_ACCEPT_THE_PARTY_MATCHING_INVITATION,
            &[],
        );
        return;
    }
    if world.matching_rooms.get(room_id).is_none()
        || world.matching_rooms.room_id_of(player).is_some()
    {
        return;
    }
    add_member(world, room_id, player);
}

// ---------------------------------------------------------------------------
// Cross-system hooks
// ---------------------------------------------------------------------------

/// Logout / disconnect (`Player.deleteMe`): leave the room, then drop off the
/// waiting list — in that order, because leaving re-adds you to it.
pub(crate) fn on_player_leave_world(world: &mut World, object_id: i32) {
    if let Some(room_id) = world.matching_rooms.room_id_of(object_id) {
        remove_member(world, room_id, object_id, false);
    }
    world.matching_rooms.remove_from_waiting_list(object_id);
}

/// Java `RequestWithDrawalParty`: leaving your *party* also leaves the
/// matching room.
pub(crate) fn on_party_withdraw(world: &mut World, object_id: i32) {
    if let Some(room_id) = world.matching_rooms.room_id_of(object_id) {
        remove_member(world, room_id, object_id, false);
    }
}

/// Java `RequestAnswerJoinParty`: accepting a party invite from someone who
/// leads a matching room also puts you in that room.
pub(crate) fn on_party_invite_accepted(world: &mut World, requestor: i32, joiner: i32) {
    if world.matching_rooms.room_id_of(joiner).is_some() {
        return;
    }
    let Some(room_id) = world.matching_rooms.room_id_of(requestor) else {
        return;
    };
    add_member(world, room_id, joiner);
}

/// `PlayerVariables.ACTIVE_CHARACTER_STYLE + CHAT_BACKGROUND`.
const CHAT_BACKGROUND_STYLE: &str = "ACTIVE_CHARACTER_STYLE_CHAT_BACKGROUND";

/// `RequestPartyMatchingAnnounce` (0xD0:0x2D4): the sender's room advertised
/// to every online player who does not block them, the sender included. With
/// no room the packet goes out bare, as Java's `writeImpl` returns early.
pub(crate) fn handle_party_matching_announce(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let room = world.matching_rooms.room_of(player).map(|r| {
        let leader = r.leader;
        let (pledge_class, clan_id) = world
            .objects
            .get_component::<Player>(&leader)
            .map_or((0, 0), |p| (i32::from(p.pledge_class), p.clan_id));
        (
            player_name_or_empty(world, leader),
            r.title.clone(),
            r.id,
            r.min_level,
            r.max_level,
            r.member_count(),
            pledge_class,
            world.clans.get(&clan_id).map_or(0, |c| c.castle_id),
            crate::game_loop::helpers::player_var_int(world, leader, CHAT_BACKGROUND_STYLE, 0),
        )
    });
    let view = room.as_ref().map(
        |(
            leader_name,
            title,
            room_id,
            min_level,
            max_level,
            members,
            pledge_class,
            castle_id,
            bg,
        )| {
            server_packets::RoomAnnounceView {
                leader_name,
                title,
                server_id: world.login.server_id.unwrap_or_default(),
                room_id: *room_id,
                min_level: *min_level,
                max_level: *max_level,
                member_count: *members,
                pledge_class: *pledge_class,
                castle_id: *castle_id,
                chat_background: *bg,
            }
        },
    );
    let packet = server_packets::ex_party_room_announce(view.as_ref());
    for oid in crate::game_loop::social::chat::online_players(world) {
        if !crate::game_loop::social::chat::block_list::is_blocked(world, oid, player) {
            send(world, oid, packet.clone());
        }
    }
}

/// `RequestPartyMatchingHistory` (0xD0:0x11E): the last rooms' titles and
/// leaders.
pub(crate) fn handle_party_matching_history(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    let packet =
        server_packets::ex_party_matching_room_history(world.matching_rooms.history.iter());
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}
