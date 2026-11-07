//! `ExMonsterDropList` — the client drop window, sub-opcode 0x01 of
//! `EX_UI_FEATURES` (0xFE:0x114). Its Drop and Spoil tabs are filled by
//! `NpcDropListUtil.sendMonsterDropList`.

use commons::network::PacketWriter;

use super::opcodes;

pub const MONSTER_DROP_TAB_DROP: u8 = 1;
pub const MONSTER_DROP_TAB_SPOIL: u8 = 2;

const MONSTER_DROP_LIST: u8 = 0x01;
/// "The client subtracts it before looking up the NPC name."
const NPC_ID_OFFSET: i32 = 1_000_000;

/// One row: the tab, the item, the amount range and the chance in percent.
/// The daily and weekly limit columns are always 0 (the infinity icon), as
/// `add(tab, itemId, min, max, chance)` leaves them.
#[derive(Debug, Clone, PartialEq)]
pub struct MonsterDropRow {
    pub tab: u8,
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    pub chance: f64,
}

pub fn ex_monster_drop_list(npc_id: i32, rows: &[MonsterDropRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_UI_FEATURES);
    w.write_u8(MONSTER_DROP_LIST);
    w.write_i32(npc_id + NPC_ID_OFFSET);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_u8(row.tab);
        w.write_i32(row.item_id);
        w.write_i64(row.min);
        w.write_i64(row.max);
        w.write_sized_string(&format!("{}%", chance_text(row.chance)));
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `DecimalFormat("0.####", Locale.ENGLISH)`: up to four decimals, trailing
/// zeros and a bare point dropped, a dot separator. "The client colors the
/// chance by dropping the last character and parsing the integer part", hence
/// the `%` the caller appends.
fn chance_text(chance: f64) -> String {
    let s = format!("{chance:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".to_string()
    } else {
        s.to_string()
    }
}
