use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode,
};
use commons::number::ToNumber;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentorListRow {
    pub object_id: i32,
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    pub online: i32,
}

/// `kind`: 1 for a mentor (or one who could be), 2 for a mentee, 0 otherwise;
/// `rows` are the other side.
#[must_use]
pub fn ex_mentor_list(kind: i32, rows: &[MentorListRow]) -> Vec<u8> {
    let mut w = opcodes::EX_MENTOR_LIST.writer();
    w.write_i32(kind);
    w.write_i32(0);
    w.write_i32(rows.len().to_i32());
    for r in rows {
        w.write_i32(r.object_id);
        w.write_string(&r.name);
        w.write_i32(r.class_id);
        w.write_i32(r.level);
        w.write_i32(r.online);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_mentor_add(name: &str, class_id: i32, level: i32) -> Vec<u8> {
    opcodes::EX_MENTOR_ADD.packet(&[Str(name), I32(class_id), I32(level)])
}

/// Always 1, then the total number of candidates, then this page's `(name,
/// class, level)`.
#[must_use]
pub fn list_mentee_waiting(total: usize, page: &[(String, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::LIST_MENTEE_WAITING.writer();
    w.write_i32(1);
    w.write_i32(total.to_i32());
    w.write_rows(page, |(name, class_id, level)| {
        [Str(name), I32(*class_id), I32(*level)]
    });
    w.into_bytes()
}
