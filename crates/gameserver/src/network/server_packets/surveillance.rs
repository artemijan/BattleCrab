//! The surveillance list windows (`serverpackets/surveillance`).

use commons::network::PacketWriter;

use super::{ex, opcodes};

/// One row of [`ex_user_watcher_target_list`].
#[derive(Debug, Clone, PartialEq)]
pub struct WatcherTarget {
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub online: bool,
}

/// `ExUserWatcherTargetList`.
pub fn ex_user_watcher_target_list(targets: &[WatcherTarget]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_USER_WATCHER_TARGET_LIST);
    w.write_i32(targets.len() as i32);
    for t in targets {
        w.write_sized_string(&t.name);
        w.write_i32(0); // proxy server id
        w.write_i32(t.level);
        w.write_i32(t.class_id);
        w.write_u8(u8::from(t.online));
    }
    w.into_bytes()
}

/// `ExUserWatcherTargetStatus`.
pub fn ex_user_watcher_target_status(name: &str, online: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_USER_WATCHER_TARGET_STATUS);
    w.write_sized_string(name);
    w.write_i32(0); // proxy server id
    w.write_u8(u8::from(online));
    w.into_bytes()
}

/// `new RelationChanged()` sent as is: the multi form with no entries.
pub fn relation_changed_empty() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::RELATION_CHANGED);
    w.write_u8(0x04); // SEND_MULTI
    w.write_i16(0);
    w.into_bytes()
}
