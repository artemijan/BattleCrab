use super::opcodes;
use commons::network::{
    Field::{self, I16, I32, Short, Str, U8},
    Opcode,
};

#[must_use]
pub fn block_list(names: &[String]) -> Vec<u8> {
    opcodes::BLOCK_LIST.rows(names, |name| [Str(name), Str("")])
}

pub struct FriendEntry {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub online: bool,
}

impl FriendEntry {
    fn fields(&self) -> [Field<'_>; 7] {
        [
            I32(self.char_id),
            Str(&self.name),
            I32(i32::from(self.online)),
            I32(self.online_id()),
            I32(self.level),
            I32(self.class_id),
            I16(0),
        ]
    }

    fn online_id(&self) -> i32 {
        if self.online { self.char_id } else { 0 }
    }
}

pub fn l2_friend_list(entries: &[FriendEntry]) -> Vec<u8> {
    opcodes::L2_FRIEND_LIST.rows(entries, FriendEntry::fields)
}

#[must_use]
pub fn friend_add_request(requestor_name: &str) -> Vec<u8> {
    opcodes::FRIEND_ADD_REQUEST.packet(&[U8(0), Str(requestor_name)])
}

/// `result` 1 = accepted.
#[must_use]
pub fn friend_add_request_result(result: i32, e: &FriendEntry) -> Vec<u8> {
    let mut w = opcodes::FRIEND_ADD_REQUEST_RESULT.writer();
    w.write_i32(result);
    w.write_fields(&e.fields());
    w.into_bytes()
}

#[must_use]
pub fn friend_remove(name: &str, response: i32) -> Vec<u8> {
    opcodes::FRIEND_REMOVE.packet(&[I32(response), Str(name)])
}

pub mod friend_status_mode {
    pub const OFFLINE: i32 = 0;
    pub const ONLINE: i32 = 1;
    pub const LEVEL: i32 = 2;
    pub const CLASS: i32 = 3;
}

#[must_use]
pub fn friend_status(mode: i32, name: &str, extra: i32) -> Vec<u8> {
    let mut w = opcodes::FRIEND_STATUS.writer();
    w.write_i32(mode);
    w.write_string(name);
    match mode {
        friend_status_mode::OFFLINE | friend_status_mode::LEVEL | friend_status_mode::CLASS => {
            w.write_i32(extra);
        }
        _ => {}
    }
    w.into_bytes()
}

#[must_use]
pub fn l2_friend_say(sender: &str, receiver: &str, message: &str) -> Vec<u8> {
    opcodes::L2_FRIEND_SAY.packet(&[I32(0), Str(receiver), Str(sender), Str(message)])
}

/// Unlike `L2FriendList`, the class comes before the level and there is no
/// trailing short.
#[must_use]
pub fn friend_list(entries: &[FriendEntry]) -> Vec<u8> {
    opcodes::FRIEND_LIST.rows(entries, |e| {
        [
            I32(e.char_id),
            Str(&e.name),
            I32(i32::from(e.online)),
            I32(e.online_id()),
            I32(e.class_id),
            I32(e.level),
        ]
    })
}

/// One wire shape for `ExFriendDetailInfo` and `ExBlockDetailInfo`, both sent
/// as `EX_FRIEND_DETAIL_INFO`.
pub struct FriendDetail {
    pub owner_id: i32,
    pub name: String,
    pub online: bool,
    pub char_id: i32,
    pub level: i32,
    pub class_id: i32,
    pub clan_id: i32,
    pub clan_crest_id: i32,
    pub clan_name: String,
    pub ally_id: i32,
    pub ally_crest_id: i32,
    pub ally_name: String,
    pub create_month: u8,
    pub create_day: u8,
    pub last_access_delay: i32,
    pub memo: String,
}

#[must_use]
pub fn ex_friend_detail_info(d: &FriendDetail) -> Vec<u8> {
    opcodes::EX_FRIEND_DETAIL_INFO.packet(&[
        I32(d.owner_id),
        Str(&d.name),
        I32(i32::from(d.online)),
        I32(d.char_id),
        Short(d.level),
        Short(d.class_id),
        I32(d.clan_id),
        I32(d.clan_crest_id),
        Str(&d.clan_name),
        I32(d.ally_id),
        I32(d.ally_crest_id),
        Str(&d.ally_name),
        U8(d.create_month),
        U8(d.create_day),
        I32(d.last_access_delay),
        Str(&d.memo),
    ])
}

#[must_use]
pub fn ex_show_contact_list(names: &[String]) -> Vec<u8> {
    opcodes::EX_RECEIVE_SHOW_POST_FRIEND.rows(names, |n| [Str(n)])
}

/// This protocol's contact confirmation is FE:0xD3; 0xD2 is the clan hall
/// auction command.
#[must_use]
pub fn ex_confirm_adding_contact(name: &str, added: bool) -> Vec<u8> {
    opcodes::EX_CONFIRM_ADDING_POST_FRIEND.packet(&[Str(name), I32(i32::from(added))])
}
