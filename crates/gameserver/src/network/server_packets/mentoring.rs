//! The mentoring packets, as a player with no mentor or mentee sees them:
//! see `game_loop::social::mentoring`.

use super::{ex, opcodes};

/// `ExMentorList` (0xFE:0x11E) for a player who is neither a mentor nor a
/// mentee: type 0 and no rows.
pub fn ex_mentor_list_empty() -> Vec<u8> {
    let mut w = ex(opcodes::EX_MENTOR_LIST);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// `ListMenteeWaiting` (0xFE:0x120): always 1, then no candidates (Java
/// gathers none).
pub fn list_mentee_waiting_empty() -> Vec<u8> {
    let mut w = ex(opcodes::EX_MENTEE_WAITING_LIST);
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}
