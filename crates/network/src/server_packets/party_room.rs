use super::opcodes;
use commons::network::{
    Field::{self, I32, Str},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use data::model::matching_room::MatchingRoom;

pub const ROOMS_PER_PAGE: usize = 64;

pub struct RoomMemberView {
    pub object_id: i32,
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    /// The member's community-board region.
    pub location: i32,
    pub member_type: i32,
    /// `(instance template id, seconds left)` re-entry penalties.
    pub instance_times: Vec<(i32, i32)>,
}

pub struct RoomListView {
    pub id: i32,
    pub title: String,
    pub location: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub max_members: i32,
    pub leader_name: String,
    /// `(class id, name)` per member, leader first.
    pub members: Vec<(i32, String)>,
}

pub struct WaitingPlayerView {
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    /// -1 for none.
    pub instance_template_id: i32,
    /// `(instance template id, seconds left)` re-entry penalties.
    pub instance_times: Vec<(i32, i32)>,
}

fn write_instance_times(w: &mut PacketWriter, times: &[(i32, i32)]) {
    w.write_i32(times.len().to_i32());
    for &(template_id, seconds_left) in times {
        w.write_i32(template_id);
        w.write_i32(seconds_left);
    }
}

/// `total` counts all matches; `rooms` is the current page only.
#[must_use]
pub fn list_party_waiting(
    total: usize,
    rooms: &[RoomListView],
    party_count: i32,
    party_member_count: i32,
) -> Vec<u8> {
    let mut w = opcodes::LIST_PARTY_WAITING.writer();
    w.write_i32(total.to_i32());
    w.write_i32(rooms.len().to_i32());
    for room in rooms {
        w.write_i32(room.id);
        w.write_string(&room.title);
        w.write_i32(room.location);
        w.write_i32(room.min_level);
        w.write_i32(room.max_level);
        w.write_i32(room.max_members);
        w.write_string(&room.leader_name);
        w.write_i32(room.members.len().to_i32());
        for (class_id, name) in &room.members {
            w.write_i32(*class_id);
            w.write_string(name);
        }
    }
    w.write_i32(party_count);
    w.write_i32(party_member_count);
    w.into_bytes()
}

pub(super) fn room_settings(room: &MatchingRoom, location: i32) -> [Field<'_>; 7] {
    [
        I32(room.id),
        I32(room.max_members),
        I32(room.min_level),
        I32(room.max_level),
        I32(room.loot),
        I32(location),
        Str(&room.title),
    ]
}

#[must_use]
pub fn party_room_info(room: &MatchingRoom, location: i32) -> Vec<u8> {
    opcodes::PARTY_ROOM_INFO.packet(&room_settings(room, location))
}

/// `recipient_type` is the member type of the player this copy goes to.
#[must_use]
pub fn ex_party_room_member(recipient_type: i32, members: &[RoomMemberView]) -> Vec<u8> {
    let mut w = opcodes::EX_PARTY_ROOM_MEMBER.writer();
    w.write_i32(recipient_type);
    w.write_i32(members.len().to_i32());
    for m in members {
        w.write_i32(m.object_id);
        w.write_string(&m.name);
        w.write_i32(m.class_id);
        w.write_i32(m.level);
        w.write_i32(m.location);
        w.write_i32(m.member_type);
        write_instance_times(&mut w, &m.instance_times);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_close_party_room() -> Vec<u8> {
    opcodes::EX_CLOSE_PARTY_ROOM.packet(&[])
}

#[must_use]
pub fn ex_ask_join_party_room(inviter_name: &str, room_title: &str) -> Vec<u8> {
    opcodes::EX_ASK_JOIN_PARTY_ROOM.packet(&[Str(inviter_name), Str(room_title)])
}

#[must_use]
pub fn ex_list_party_matching_waiting_room(total: usize, players: &[WaitingPlayerView]) -> Vec<u8> {
    let mut w = opcodes::EX_LIST_PARTY_MATCHING_WAITING_ROOM.writer();
    w.write_i32(total.to_i32());
    w.write_i32(players.len().to_i32());
    for p in players {
        w.write_string(&p.name);
        w.write_i32(p.class_id);
        w.write_i32(p.level);
        w.write_i32(p.instance_template_id);
        write_instance_times(&mut w, &p.instance_times);
    }
    w.into_bytes()
}
