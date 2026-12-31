//! Friend packets (G10) and the block list that shares their table.

use super::opcodes;
use commons::network::{
    Field::{self, I16, I32, Str, U8},
    Opcode,
};

/// Port of `serverpackets/BlockListPacket` — the ignore list, one entry per
/// blocked character.
///
/// Java writes the name looked up through `CharInfoTable` plus an empty second
/// string its own source labels `// memo ?`. The column does exist
/// (`character_friends.memo`) but nothing upstream writes it through this
/// packet, so the empty string is the faithful field rather than a stub.
#[must_use]
pub fn block_list(names: &[String]) -> Vec<u8> {
    opcodes::BLOCK_LIST.rows(names, |name| [Str(name), Str("")])
}

/// One friend entry + live online flag, assembled by `game_loop/social/friends.rs`.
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
            I16(0), // "Always 0 on retail"
        ]
    }

    /// The object id a client can address; an offline friend has none.
    fn online_id(&self) -> i32 {
        if self.online { self.char_id } else { 0 }
    }
}

/// `serverpackets/friend/L2FriendList` — the enter-world friend roster.
pub fn l2_friend_list(entries: &[FriendEntry]) -> Vec<u8> {
    opcodes::L2_FRIEND_LIST.rows(entries, FriendEntry::fields)
}

/// `serverpackets/friend/FriendAddRequest` — the invite popup.
#[must_use]
pub fn friend_add_request(requestor_name: &str) -> Vec<u8> {
    opcodes::FRIEND_ADD_REQUEST.packet(&[U8(0), Str(requestor_name)])
}

/// `serverpackets/friend/FriendAddRequestResult` — pushes the new friend into
/// the client-side list (result 1 = accepted).
#[must_use]
pub fn friend_add_request_result(result: i32, e: &FriendEntry) -> Vec<u8> {
    let mut w = opcodes::FRIEND_ADD_REQUEST_RESULT.writer();
    w.write_i32(result);
    w.write_fields(&e.fields());
    w.into_bytes()
}

/// `serverpackets/friend/FriendRemove`.
#[must_use]
pub fn friend_remove(name: &str, response: i32) -> Vec<u8> {
    opcodes::FRIEND_REMOVE.packet(&[I32(response), Str(name)])
}

/// `FriendStatus` modes.
pub mod friend_status_mode {
    pub const OFFLINE: i32 = 0;
    pub const ONLINE: i32 = 1;
    pub const LEVEL: i32 = 2;
    pub const CLASS: i32 = 3;
}

/// `serverpackets/friend/FriendStatus` — login/logout/level/class pings to
/// everyone who has this player friended.
#[must_use]
pub fn friend_status(mode: i32, name: &str, extra: i32) -> Vec<u8> {
    let mut w = opcodes::FRIEND_STATUS.writer();
    w.write_i32(mode);
    w.write_string(name);
    match mode {
        friend_status_mode::OFFLINE | friend_status_mode::LEVEL | friend_status_mode::CLASS => {
            w.write_i32(extra);
        }
        _ => {} // ONLINE writes nothing extra
    }
    w.into_bytes()
}

/// `serverpackets/friend/L2FriendSay` — a `RequestSendFriendMsg` delivery.
#[must_use]
pub fn l2_friend_say(sender: &str, receiver: &str, message: &str) -> Vec<u8> {
    opcodes::L2_FRIEND_SAY.packet(&[I32(0), Str(receiver), Str(sender), Str(message)])
}

/// `serverpackets/friend/FriendList` (0x58) — the friend list
/// `RequestExFriendListExtended` asks for. Unlike `L2FriendList` it names the
/// class before the level, and has no trailing short.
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

/// The fields of `ExFriendDetailInfo` / `ExBlockDetailInfo` (one wire shape,
/// both written under `EX_FRIEND_DETAIL_INFO`).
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
        I16(d.level as i16),
        I16(d.class_id as i16),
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

/// `serverpackets/ExShowContactList` — the mail contact names.
#[must_use]
pub fn ex_show_contact_list(names: &[String]) -> Vec<u8> {
    opcodes::EX_RECEIVE_SHOW_POST_FRIEND.rows(names, |n| [Str(n)])
}

/// `serverpackets/ExConfirmAddingContact` — whether a contact was added.
///
/// J, fixed: Java sends it as `EX_AGIT_AUCTION_CMD` (FE:0xD2), High Five's
/// number for this packet; on this protocol 0xD2 is the clan-hall auction
/// command and the contact confirmation is `EX_CONFIRM_ADDING_POST_FRIEND`
/// (FE:0xD3), as `ExShowContactList` moved from 0xD3 to 0xD4.
#[must_use]
pub fn ex_confirm_adding_contact(name: &str, added: bool) -> Vec<u8> {
    opcodes::EX_CONFIRM_ADDING_POST_FRIEND.packet(&[Str(name), I32(i32::from(added))])
}
