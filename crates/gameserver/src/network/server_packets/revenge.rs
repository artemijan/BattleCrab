//! The revenge history (Java `serverpackets/revenge`).

use commons::network::PacketWriter;

use super::opcodes;
use crate::db::RevengeRow;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// `ExPvpBookShareRevengeList`: one page holding every entry, each with
/// whether its killer is online.
pub fn ex_pvpbook_share_revenge_list(entries: &[(&RevengeRow, bool)]) -> Vec<u8> {
    let mut w = header(opcodes::EX_PVPBOOK_SHARE_REVENGE_LIST);
    w.write_u8(1); // CurrentPage
    w.write_u8(1); // MaxPage
    w.write_i32(entries.len() as i32);
    for (r, killer_online) in entries {
        w.write_i32(r.kind);
        w.write_i32((r.kill_time / 1000) as i32);
        w.write_i32(r.show_location_remaining);
        w.write_i32(r.teleport_remaining);
        w.write_i32(r.shared_teleport_remaining);
        w.write_i32(0); // KilledUserDBID
        w.write_sized_string(&r.victim.name);
        w.write_sized_string(&r.victim.clan);
        w.write_i32(r.victim.level);
        w.write_i32(r.victim.race);
        w.write_i32(r.victim.class_id);
        w.write_i32(0); // KillUserDBID
        w.write_sized_string(&r.killer.name);
        w.write_sized_string(&r.killer.clan);
        w.write_i32(r.killer.level);
        w.write_i32(r.killer.race);
        w.write_i32(r.killer.class_id);
        w.write_i32(if *killer_online { 2 } else { 0 });
        w.write_i32(0); // KillUserKarma
        w.write_i32((r.share_time / 1000) as i32);
    }
    w.into_bytes()
}

/// `ExPvpBookShareRevengeKillerLocation`.
pub fn ex_pvpbook_share_revenge_killer_location(name: &str, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION);
    w.write_sized_string(name);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// `ExPvpBookShareRevengeNewRevengeInfo`.
pub fn ex_pvpbook_share_revenge_new_revenge_info(kind: i32, victim: &str, killer: &str) -> Vec<u8> {
    let mut w = header(opcodes::EX_PVPBOOK_SHARE_REVENGE_NEW_REVENGEINFO);
    w.write_i32(kind);
    w.write_sized_string(victim);
    w.write_sized_string(killer);
    w.into_bytes()
}

/// `PvpBookList`: Java's placeholder, the same made-up killer every time.
pub fn pvp_book_list(now_secs: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_PVPBOOK_LIST);
    w.write_i32(4); // show killer's location count
    w.write_i32(5); // teleport count
    w.write_i32(1); // killer count
    w.write_sized_string("killer0");
    w.write_sized_string("clanKiller0");
    w.write_i32(15); // level
    w.write_i32(2); // race
    w.write_i32(10); // class
    w.write_i32(now_secs); // kill time
    w.write_u8(1); // online
    w.into_bytes()
}
