use crate::game_loop::helpers::{
    get_others_in_matching_room, player_and_fields, send_sm_to_player as send_sm,
    send_to_player as send,
};
use commons::number::ToNumber;
use data::model::components;
use data::model::components::social::{PartyRef, TransactionKind};
// Sent on every room membership change: the CLAN block of UserInfo carries the
// in-matching-room flag.
use crate::game_loop::character::player_info;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::space::instances;
use data::model::Player;

use crate::game_loop::world::World;
use data::model::matching_room::{MatchingMemberType, RoomKind, RoomLevelFilter};
use network::client_packets as cp;
use network::server_packets::{
    self, ROOMS_PER_PAGE, RoomListView, RoomMemberView, SmParam, WaitingPlayerView, sm_ids,
};

pub(crate) fn location_of(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<components::space::Position>(&object_id)
        .map_or(0, |p| world.data.map_region.bbs_at(p.x, p.y))
}

fn level_of(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |p: &Player| p.level)
}

fn member_type(world: &World, room_id: i32, object_id: i32) -> MatchingMemberType {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return MatchingMemberType::WaitingPlayer;
    };
    if room.is_leader(object_id) {
        return MatchingMemberType::PartyLeader;
    }
    let party_of = |oid: i32| {
        world
            .comp_opt::<PartyRef>(oid)
            .map(|components::social::PartyRef(id)| *id)
    };
    match (party_of(room.leader), party_of(object_id)) {
        (Some(a), Some(b)) if a == b => MatchingMemberType::PartyMember,
        _ => MatchingMemberType::WaitingPlayer,
    }
}

fn member_views(world: &mut World, room_id: i32) -> Vec<RoomMemberView> {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return Vec::new();
    };
    room.all_members()
        .into_iter()
        .filter_map(|oid| {
            let instance_times = instances::instance_times_left(world, oid);
            let p = world.objects.get_component::<Player>(&oid)?;
            Some(RoomMemberView {
                object_id: oid,
                name: p.name.clone(),
                class_id: p.class_id,
                level: p.level,
                location: location_of(world, oid),
                member_type: member_type(world, room_id, oid).id(),
                instance_times,
            })
        })
        .collect()
}

fn room_info_packet(world: &World, room_id: i32) -> Option<Vec<u8>> {
    let room = world.matching_rooms.get(room_id)?;
    let location = location_of(world, room.leader);
    Some(server_packets::party_room_info(room, location))
}

fn broadcast_member_list(world: &mut World, room_id: i32) {
    let views = member_views(world, room_id);
    let Some(room) = world.matching_rooms.get(room_id) else {
        return;
    };
    for oid in room.all_members() {
        let pkt =
            server_packets::ex_party_room_member(member_type(world, room_id, oid).id(), &views);
        send(world, oid, pkt);
    }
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

/// The room registry is the authority; only this function writes the
/// `InMatchingRoom` mirror.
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

pub(crate) fn handle_request_party_match_config(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some([page, location, level_filter]) = cp::party::read_room_list_request(body) else {
        return;
    };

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
        RoomLevelFilter::from_wire(level_filter),
        location,
        page,
    );
}

fn send_room_list(world: &World, player: i32, filter: RoomLevelFilter, location: i32, page: i32) {
    let level = level_of(world, player);
    let ids = world
        .matching_rooms
        .find_rooms(location, filter, level, |leader| location_of(world, leader));
    let total = ids.len();
    let start = (page.max(1).to_usize() - 1) * ROOMS_PER_PAGE;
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
            world.parties.len().to_i32(),
            (world
                .parties
                .values()
                .map(|p| p.members.len())
                .sum::<usize>())
            .to_i32(),
        ),
    );
}

pub(crate) fn handle_request_party_match_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestPartyMatchList::read(body) else {
        return;
    };
    let existing = world.matching_rooms.room_id_of(player);

    match existing {
        None if pkt.room_id <= 0 => {
            let level = world
                .objects
                .get_component::<Player>(&player)
                .map_or(0, |p| p.level);
            if level < pkt.min_level || level > pkt.max_level {
                send_sm(
                    world,
                    player,
                    sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM,
                    &[],
                );
                return;
            }
            let title = pkt.title.clone();
            let room_id = world.matching_rooms.create_room(
                RoomKind::Party,
                title,
                pkt.loot_type,
                pkt.min_level,
                pkt.max_level,
                pkt.max_members.max(1),
                player,
            );
            world.matching_rooms.remove_from_waiting_list(player);
            set_in_room_flag(world, player, true);
            if let Some(info) = room_info_packet(world, room_id) {
                send(world, player, info);
            }
            broadcast_member_list(world, room_id);
            player_info::broadcast_user_info_of(world, player, &[data::enums::UserInfoType::Clan]);

            send_room_list(world, player, RoomLevelFilter::All, -1, 1);
            send_sm(world, player, sm_ids::YOU_HAVE_CREATED_A_PARTY_ROOM, &[]);
            record_history(world, room_id);
        }
        None => {}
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
                room.max_members = pkt.max_members.max(1);
                room.title.clone_from(&pkt.title);
            }
            broadcast_room_info(world, room_id);
        }
    }
}

pub(crate) fn handle_exit_waiting_room(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    world.matching_rooms.remove_from_waiting_list(player);
}

pub(crate) fn handle_list_waiting_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pkt) = cp::party::RequestListPartyMatchingWaitingRoom::read(body) else {
        return;
    };

    let query = pkt.query.unwrap_or_default().to_lowercase();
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
                && (query.is_empty() || p.name.to_lowercase().contains(&query))
        })
        .collect();

    let total = matches.len();
    let start = (pkt.page.max(1).to_usize() - 1) * ROOMS_PER_PAGE;
    let rows: Vec<WaitingPlayerView> = matches
        .into_iter()
        .skip(start)
        .take(ROOMS_PER_PAGE)
        .filter_map(|oid| {
            let instance_times = instances::instance_times_left(world, oid);
            let p = world.objects.get_component::<Player>(&oid)?;
            Some(WaitingPlayerView {
                name: p.name.clone(),
                class_id: p.class_id,
                level: p.level,
                instance_template_id: instances::current_template_id(world, oid),
                instance_times,
            })
        })
        .collect();
    send(
        world,
        player,
        server_packets::ex_list_party_matching_waiting_room(total, &rows),
    );
}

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

pub(super) fn enter(world: &mut World, room_id: i32, player: i32) -> bool {
    let Some(room) = world.matching_rooms.get_mut(room_id) else {
        return false;
    };
    room.members.push(player);
    world.matching_rooms.remove_from_waiting_list(player);
    set_in_room_flag(world, player, true);
    player_info::broadcast_user_info_of(world, player, &[data::enums::UserInfoType::Clan]);
    true
}

/// Leaving puts the player back on the looking-for-party list. Returns (leader
/// changed, room is gone).
pub(super) fn leave(world: &mut World, room_id: i32, player: i32) -> Option<(bool, bool)> {
    let outcome = world.matching_rooms.remove_member(room_id, player)?;
    set_in_room_flag(world, player, false);
    player_info::broadcast_user_info_of(world, player, &[data::enums::UserInfoType::Clan]);
    world.matching_rooms.add_to_waiting_list(player);
    Some(outcome)
}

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
    if !enter(world, room_id, player) {
        return false;
    }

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
    if let Some(info) = room_info_packet(world, room_id) {
        send(world, player, info);
    }
    let pkt =
        server_packets::ex_party_room_member(member_type(world, room_id, player).id(), &views);
    send(world, player, pkt);
    true
}

fn remove_member_party(world: &mut World, room_id: i32, player: i32, kicked: bool) {
    let Some((leader_changed, room_deleted)) = leave(world, room_id, player) else {
        return;
    };

    if !room_deleted {
        let name = player_name_or_empty(world, player);
        let members: Vec<i32> = world
            .matching_rooms
            .get(room_id)
            .map_or_default(data::model::matching_room::MatchingRoom::all_members);
        let views = member_views(world, room_id);
        let info = room_info_packet(world, room_id);
        for oid in members {
            if let Some(info) = info.clone() {
                send(world, oid, info);
            }
            let pkt =
                server_packets::ex_party_room_member(member_type(world, room_id, oid).id(), &views);
            send(world, oid, pkt);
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
            if leader_changed {
                send_sm(
                    world,
                    oid,
                    sm_ids::THE_LEADER_OF_THE_PARTY_ROOM_HAS_CHANGED,
                    &[],
                );
            }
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

fn disband(world: &mut World, room_id: i32) {
    let close = server_packets::ex_close_party_room();
    disband_room(
        world,
        room_id,
        sm_ids::THE_PARTY_ROOM_HAS_BEEN_DISBANDED,
        &close,
    );
}

pub(super) fn disband_room(world: &mut World, room_id: i32, line: i16, close: &[u8]) {
    let Some(room) = world.matching_rooms.remove_room(room_id) else {
        return;
    };
    for oid in room.all_members() {
        send_sm(world, oid, line, &[]);
        send(world, oid, close.to_vec());
        set_in_room_flag(world, oid, false);
        player_info::broadcast_user_info_of(world, oid, &[data::enums::UserInfoType::Clan]);
        world.matching_rooms.add_to_waiting_list(oid);
    }
}

pub(crate) fn handle_request_party_match_detail(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some([room_id, location, level]) = cp::party::read_party_match_detail(body) else {
        return;
    };
    if world.matching_rooms.room_id_of(player).is_some() {
        return;
    }
    let room_id = if room_id > 0 {
        world
            .matching_rooms
            .get(room_id)
            .filter(|r| r.kind == RoomKind::Party)
            .map(|r| r.id)
    } else {
        world
            .matching_rooms
            .find_room_at(location, level, |leader| location_of(world, leader))
    };
    if let Some(room_id) = room_id {
        add_member(world, room_id, player);
    }
}

pub(crate) fn handle_oust_from_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target)) = player_and_fields::<i32>(world, client_id, body) else {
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

pub(crate) fn handle_dismiss_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, room_id)) = player_and_fields::<i32>(world, client_id, body) else {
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

pub(crate) fn handle_withdraw_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, packet_room)) = player_and_fields::<i32>(world, client_id, body) else {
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

pub(crate) fn handle_ask_join_party_room(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, name)) = player_and_fields::<String>(world, client_id, body) else {
        return;
    };
    let Some((_, target)) = crate::game_loop::party::find_player_by_name(world, &name) else {
        send_sm(world, player, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    };
    if target == player {
        return;
    }
    if crate::game_loop::character::requests::is_processing_request(world, target) {
        let target_name = player_name_or_empty(world, target);
        send_sm(
            world,
            player,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::PlayerName(target_name)],
        );
        return;
    }
    let Some(room_id) = world.matching_rooms.room_id_of(player) else {
        return;
    };
    crate::game_loop::character::requests::on_transaction_request(
        world,
        player,
        target,
        TransactionKind::PartyRoom,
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
    use crate::game_loop::character::requests;

    let Some((player, answer)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };

    let Some(partner) = requests::requester_for(world, player, TransactionKind::PartyRoom) else {
        send_sm(world, player, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    };
    if answer == 1 && !requests::is_request_expired(world, partner) {
        let Some(room_id) = world.matching_rooms.room_id_of(partner) else {
            return;
        };
        if world.matching_rooms.room_id_of(player).is_none() {
            add_member(world, room_id, player);
        }
    } else {
        send_sm(
            world,
            partner,
            sm_ids::THE_RECIPIENT_OF_YOUR_INVITATION_DID_NOT_ACCEPT_THE_PARTY_MATCHING_INVITATION,
            &[],
        );
    }
    requests::clear_active_request(world, player);
    requests::on_transaction_response(world, partner);
}

/// Leave the room before dropping off the waiting list: leaving re-adds the
/// player to it.
pub(crate) fn on_player_leave_world(world: &mut World, object_id: i32) {
    if let Some(room_id) = world.matching_rooms.room_id_of(object_id) {
        remove_member(world, room_id, object_id, false);
    }
    world.matching_rooms.remove_from_waiting_list(object_id);
}

pub(crate) fn on_party_withdraw(world: &mut World, object_id: i32) {
    if let Some(room_id) = world.matching_rooms.room_id_of(object_id) {
        remove_member(world, room_id, object_id, false);
    }
}

pub(crate) fn on_party_invite_accepted(world: &mut World, requestor: i32, joiner: i32) {
    if world.matching_rooms.room_id_of(joiner).is_some() {
        return;
    }
    let Some(room_id) = world.matching_rooms.room_id_of(requestor) else {
        return;
    };
    add_member(world, room_id, joiner);
}

pub(crate) fn record_history(world: &mut World, room_id: i32) {
    let Some(room) = world.matching_rooms.get(room_id) else {
        return;
    };
    let title = room.title.clone();
    let leader = crate::game_loop::helpers::player_name_or_empty(world, room.leader);
    world
        .matching_rooms
        .add_history(title.clone(), leader.clone());
    // Only the DB `title` column is VARCHAR(21); the in-memory history keeps
    // the whole title.
    let _ = world.db.send(db::DbCommand::InsertPartyMatchingHistory {
        title: title.chars().take(21).collect(),
        leader,
    });
}

pub(crate) fn handle_request_party_matching_history(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let rows: Vec<(String, String)> = world.matching_rooms.history.iter().cloned().collect();
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        server_packets::ex_party_matching_room_history(&rows),
    );
}
