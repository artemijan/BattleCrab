//! The PK penalty list windows (`serverpackets/pk`).

use super::{ex, opcodes};

/// One character of [`ex_pk_penalty_list`]; the name comes padded.
#[derive(Debug, Clone, PartialEq)]
pub struct PkPenaltyRow {
    pub object_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
}

/// `ExPkPenaltyList`.
pub fn ex_pk_penalty_list(last_pk_time: i32, rows: &[PkPenaltyRow]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PK_PENALTY_LIST);
    w.write_i32(last_pk_time);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i32(r.object_id);
        w.write_string(&r.name);
        w.write_i32(r.level);
        w.write_i32(r.class_id);
    }
    w.into_bytes()
}

/// `ExPkPenaltyListOnlyLoc`: object id and x, y, z per character.
pub fn ex_pk_penalty_list_only_loc(last_pk_time: i32, rows: &[(i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PK_PENALTY_LIST_ONLY_LOC);
    w.write_i32(last_pk_time);
    w.write_i32(rows.len() as i32);
    for &(oid, x, y, z) in rows {
        w.write_i32(oid);
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}
