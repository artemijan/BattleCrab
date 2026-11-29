//! `ExRaidDropItemAnnounce`.

use super::{ex, opcodes};

/// The killer, the boss's npc id plus 1 000 000, and up to three items.
pub fn ex_raid_drop_item_announce(killer_name: &str, npc_id: i32, items: &[i32]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RAID_DROP_ITEM_ANNOUNCE);
    w.write_sized_string(killer_name);
    w.write_i32(npc_id + 1_000_000);
    w.write_i32(items.len() as i32);
    for &id in items {
        w.write_i32(id);
    }
    w.into_bytes()
}
