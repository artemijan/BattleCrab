//! Mentoring server packets. The flow lives in
//! [`crate::game_loop::social::mentoring`].

use super::ex;
use super::opcodes;

/// One row of `ExMentorList`: object id, name, class, level, online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentorListRow {
    pub object_id: i32,
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    pub online: i32,
}

/// `ExMentorList`: 1 for a mentor (or one who could be), 2 for a mentee, 0
/// otherwise; then the other side.
pub fn ex_mentor_list(kind: i32, rows: &[MentorListRow]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MENTOR_LIST);
    w.write_i32(kind);
    w.write_i32(0);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i32(r.object_id);
        w.write_string(&r.name);
        w.write_i32(r.class_id);
        w.write_i32(r.level);
        w.write_i32(r.online);
    }
    w.into_bytes()
}

/// `ExMentorAdd`: the offer, to the would-be mentee.
pub fn ex_mentor_add(name: &str, class_id: i32, level: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MENTOR_ADD);
    w.write_string(name);
    w.write_i32(class_id);
    w.write_i32(level);
    w.into_bytes()
}

/// `ListMenteeWaiting`: always 1, then the candidates in all, then this
/// page's `(name, class, level)`.
pub fn list_mentee_waiting(total: usize, page: &[(String, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::LIST_MENTEE_WAITING);
    w.write_i32(1);
    w.write_i32(total as i32);
    w.write_i32(page.len() as i32);
    for (name, class_id, level) in page {
        w.write_string(name);
        w.write_i32(*class_id);
        w.write_i32(*level);
    }
    w.into_bytes()
}
