//! The Essence quest window: `serverpackets/quest` (`ExQuestDialog`,
//! `ExQuestNotification`, `ExQuestNotificationAll`, `ExQuestUI`,
//! `ExQuestAcceptableList`, `ExTeleportUI`).

use super::{ex, opcodes};

/// `ExQuestDialog` (0xFE:0x339): the accept/end popup for one quest.
pub fn ex_quest_dialog(quest_id: i32, dialog_type: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_QUEST_DIALOG);
    w.write_i32(quest_id);
    w.write_i32(dialog_type);
    w.into_bytes()
}

/// `ExQuestNotification` (0xFE:0x33A): one quest's progress count and state.
pub fn ex_quest_notification(quest_id: i32, count: i32, state: u8) -> Vec<u8> {
    let mut w = ex(opcodes::EX_QUEST_NOTIFICATION);
    w.write_i32(quest_id);
    w.write_i32(count);
    w.write_u8(state);
    w.into_bytes()
}

/// `ExQuestNotificationAll` (0xFE:0x33B): `(id, count)` per active quest.
/// Java collects them into a `HashMap`, so the client takes them in any order.
pub fn ex_quest_notification_all(entries: &[(i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_QUEST_NOTIFICATION_ALL);
    w.write_i32(entries.len() as i32);
    for &(id, count) in entries {
        w.write_i32(id);
        w.write_i32(count);
    }
    w.into_bytes()
}

/// `ExQuestUI` (0xFE:0x33C): `(id, count, state)` per quest state, then the
/// number of started ones.
pub fn ex_quest_ui(entries: &[(i32, i32, u8)], active_count: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_QUEST_UI);
    w.write_i32(entries.len() as i32);
    for &(id, count, state) in entries {
        w.write_i32(id);
        w.write_i32(count);
        w.write_u8(state);
    }
    w.write_i32(active_count);
    w.into_bytes()
}

/// `ExQuestAcceptableList` (0xFE:0x33E): the quests the player may take now.
pub fn ex_quest_acceptable_list(quest_ids: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_QUEST_ACCEPTABLE_LIST);
    w.write_i32(quest_ids.len() as i32);
    for &id in quest_ids {
        w.write_i32(id);
    }
    w.into_bytes()
}

/// `ExTeleportUI` (0xFE:0x31F): the price ratio, always 1.
pub fn ex_teleport_ui() -> Vec<u8> {
    let mut w = ex(opcodes::EX_TELEPORT_UI);
    w.write_i32(1);
    w.into_bytes()
}
