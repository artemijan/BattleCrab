use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode,
};
use commons::number::ToNumber;
use data::model::matching_room::MatchingRoom;

#[must_use]
pub fn ex_open_mpcc() -> Vec<u8> {
    opcodes::EX_OPEN_MPCC.packet(&[])
}

#[must_use]
pub fn ex_close_mpcc() -> Vec<u8> {
    opcodes::EX_CLOSE_MPCC.packet(&[])
}

#[must_use]
pub fn ex_ask_join_mpcc(requestor_name: &str) -> Vec<u8> {
    opcodes::EX_ASK_JOIN_MPCC.packet(&[Str(requestor_name), I32(0)])
}

/// `mode` 1: a party joined; 0: it left.
#[must_use]
pub fn ex_mpcc_party_info_update(
    leader_name: &str,
    leader_object_id: i32,
    member_count: i32,
    mode: i32,
) -> Vec<u8> {
    opcodes::EX_MPCC_PARTY_INFO_UPDATE.packet(&[
        Str(leader_name),
        I32(leader_object_id),
        I32(member_count),
        I32(mode),
    ])
}

/// `(name, object id, class id)`, in party order, leader first.
pub struct PartyMemberInfoView {
    pub name: String,
    pub object_id: i32,
    pub class_id: i32,
}

#[must_use]
pub fn ex_mpcc_show_party_member_info(members: &[PartyMemberInfoView]) -> Vec<u8> {
    opcodes::EX_MPCC_SHOW_PARTY_MEMBER_INFO.rows(members, |m| {
        [Str(&m.name), I32(m.object_id), I32(m.class_id)]
    })
}

pub struct MpccRoomListView {
    pub id: i32,
    pub title: String,
    pub member_count: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub location: i32,
    pub max_members: i32,
    pub leader_name: String,
}

/// `total` is the unpaged match count; `rooms` is the current page.
#[must_use]
pub fn ex_list_mpcc_waiting(total: usize, rooms: &[MpccRoomListView]) -> Vec<u8> {
    let mut w = opcodes::EX_LIST_MPCC_WAITING.writer();
    w.write_i32s(&[total.to_i32(), rooms.len().to_i32()]);
    for r in rooms {
        w.write_i32(r.id);
        w.write_string(&r.title);
        w.write_i32s(&[r.member_count, r.min_level, r.max_level]);
        w.write_i32s(&[r.location, r.max_members]);
        w.write_string(&r.leader_name);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_mpcc_room_info(room: &MatchingRoom, location: i32) -> Vec<u8> {
    opcodes::EX_MPCC_ROOM_INFO.packet(&super::party_room::room_settings(room, location))
}

/// Level comes before class id here; `ex_manage_mpcc_room_member` writes class
/// id first.
pub struct MpccRoomMemberView {
    pub object_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub location: i32,
    /// 3 channel leader, 4 channel party member, 5 waiting party, 6 waiting
    /// player without a party.
    pub member_type: i32,
}

#[must_use]
pub fn ex_mpcc_room_member(recipient_type: i32, members: &[MpccRoomMemberView]) -> Vec<u8> {
    let mut w = opcodes::EX_MPCC_ROOM_MEMBER.writer();
    w.write_i32(recipient_type);
    w.write_rows(members, |m| {
        [
            I32(m.object_id),
            Str(&m.name),
            I32(m.level),
            I32(m.class_id),
            I32(m.location),
            I32(m.member_type),
        ]
    });
    w.into_bytes()
}

/// `mode`: 0 add, 1 update, 2 delete.
#[must_use]
pub fn ex_manage_mpcc_room_member(mode: i32, m: &MpccRoomMemberView) -> Vec<u8> {
    opcodes::EX_MANAGE_PARTY_ROOM_MEMBER.packet(&[
        I32(mode),
        I32(m.object_id),
        Str(&m.name),
        I32(m.class_id),
        I32(m.level),
        I32(m.location),
        I32(m.member_type),
    ])
}

#[must_use]
pub fn ex_dissmiss_mpcc_room() -> Vec<u8> {
    opcodes::EX_DISSMISS_MPCC_ROOM.packet(&[])
}

#[must_use]
pub fn ex_mpcc_partymaster_list(names: &[String]) -> Vec<u8> {
    opcodes::EX_MPCC_PARTYMASTER_LIST.rows(names, |n| [Str(n)])
}

#[must_use]
pub fn ex_multi_party_command_channel_info(
    leader_name: &str,
    member_count: i32,
    parties: &[(String, i32, i32)],
) -> Vec<u8> {
    let mut w = opcodes::EX_MULTI_PARTY_COMMAND_CHANNEL_INFO.writer();
    w.write_string(leader_name);
    w.write_i32(0);
    w.write_i32(member_count);
    w.write_rows(parties, |(name, leader_oid, count)| {
        [Str(name), I32(*leader_oid), I32(*count)]
    });
    w.into_bytes()
}
