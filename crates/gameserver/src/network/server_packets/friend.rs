//! Friend packets (G10) and the block list that shares their table.

use commons::network::PacketWriter;

use super::ex;
use super::opcodes;

/// Port of `serverpackets/BlockListPacket` — the ignore list, one entry per
/// blocked character.
///
/// Java writes the name looked up through `CharInfoTable` plus an empty second
/// string its own source labels `// memo ?`. The column does exist
/// (`character_friends.memo`) but nothing upstream writes it through this
/// packet, so the empty string is the faithful field rather than a stub.
pub fn block_list(names: &[String]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::BLOCK_LIST);
    w.write_i32(names.len() as i32);
    for name in names {
        w.write_string(name);
        w.write_string("");
    }
    w.into_bytes()
}

/// One friend entry + live online flag, assembled by `game_loop/social/friends.rs`.
pub struct FriendEntry {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub online: bool,
}

/// `serverpackets/friend/L2FriendList` — the enter-world friend roster.
pub fn l2_friend_list(entries: &[FriendEntry]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::L2_FRIEND_LIST);
    w.write_i32(entries.len() as i32);
    for e in entries {
        w.write_i32(e.char_id);
        w.write_string(&e.name);
        w.write_i32(e.online as i32);
        w.write_i32(if e.online { e.char_id } else { 0 });
        w.write_i32(e.level);
        w.write_i32(e.class_id);
        w.write_i16(0);
    }
    w.into_bytes()
}

/// `serverpackets/friend/FriendAddRequest` — the invite popup.
pub fn friend_add_request(requestor_name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FRIEND_ADD_REQUEST);
    w.write_u8(0);
    w.write_string(requestor_name);
    w.into_bytes()
}

/// `serverpackets/friend/FriendAddRequestResult` — pushes the new friend into
/// the client-side list (result 1 = accepted).
pub fn friend_add_request_result(result: i32, e: &FriendEntry) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FRIEND_ADD_REQUEST_RESULT);
    w.write_i32(result);
    w.write_i32(e.char_id);
    w.write_string(&e.name);
    w.write_i32(e.online as i32);
    w.write_i32(if e.online { e.char_id } else { 0 });
    w.write_i32(e.level);
    w.write_i32(e.class_id);
    w.write_i16(0); // "Always 0 on retail"
    w.into_bytes()
}

/// `serverpackets/friend/FriendRemove`.
pub fn friend_remove(name: &str, response: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FRIEND_REMOVE);
    w.write_i32(response);
    w.write_string(name);
    w.into_bytes()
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
pub fn friend_status(mode: i32, name: &str, extra: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FRIEND_STATUS);
    w.write_i32(mode);
    w.write_string(name);
    match mode {
        friend_status_mode::OFFLINE | friend_status_mode::LEVEL | friend_status_mode::CLASS => {
            w.write_i32(extra)
        }
        _ => {} // ONLINE writes nothing extra
    }
    w.into_bytes()
}

/// `serverpackets/friend/L2FriendSay` — a `RequestSendFriendMsg` delivery.
pub fn l2_friend_say(sender: &str, receiver: &str, message: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::L2_FRIEND_SAY);
    w.write_i32(0);
    w.write_string(receiver);
    w.write_string(sender);
    w.write_string(message);
    w.into_bytes()
}

/// `serverpackets/friend/FriendList` (0x58) — the friend list
/// `RequestExFriendListExtended` asks for. `L2FriendList` without its trailing
/// short.
pub fn friend_list(entries: &[FriendEntry]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FRIEND_LIST);
    w.write_i32(entries.len() as i32);
    for e in entries {
        w.write_i32(e.char_id);
        w.write_string(&e.name);
        w.write_i32(e.online as i32);
        w.write_i32(if e.online { e.char_id } else { 0 });
        w.write_i32(e.class_id);
        w.write_i32(e.level);
    }
    w.into_bytes()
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

pub fn ex_friend_detail_info(d: &FriendDetail) -> Vec<u8> {
    let mut w = ex(opcodes::EX_FRIEND_DETAIL_INFO);
    w.write_i32(d.owner_id);
    w.write_string(&d.name);
    w.write_i32(d.online as i32);
    w.write_i32(d.char_id);
    w.write_i16(d.level as i16);
    w.write_i16(d.class_id as i16);
    w.write_i32(d.clan_id);
    w.write_i32(d.clan_crest_id);
    w.write_string(&d.clan_name);
    w.write_i32(d.ally_id);
    w.write_i32(d.ally_crest_id);
    w.write_string(&d.ally_name);
    w.write_u8(d.create_month);
    w.write_u8(d.create_day);
    w.write_i32(d.last_access_delay);
    w.write_string(&d.memo);
    w.into_bytes()
}

/// `serverpackets/ExShowContactList` — the mail contact names.
pub fn ex_show_contact_list(names: &[String]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RECEIVE_SHOW_POST_FRIEND);
    w.write_i32(names.len() as i32);
    for n in names {
        w.write_string(n);
    }
    w.into_bytes()
}

/// `serverpackets/ExConfirmAddingContact` — whether a contact was added.
///
/// J, fixed: Java sends it as `EX_AGIT_AUCTION_CMD` (FE:0xD2), High Five's
/// number for this packet; on this protocol 0xD2 is the clan-hall auction
/// command and the contact confirmation is `EX_CONFIRM_ADDING_POST_FRIEND`
/// (FE:0xD3), as `ExShowContactList` moved from 0xD3 to 0xD4.
pub fn ex_confirm_adding_contact(name: &str, added: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CONFIRM_ADDING_POST_FRIEND);
    w.write_string(name);
    w.write_i32(added as i32);
    w.into_bytes()
}
