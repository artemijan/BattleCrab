//! Henna / dye symbol packets (G16). Ports of `serverpackets/HennaInfo`,
//! `HennaEquipList`, `HennaRemoveList`, `HennaItemDrawInfo`,
//! `HennaItemRemoveInfo` and the Essence `newhenna/NewHennaList`,
//! `NewHennaEquip`, `NewHennaUnequip`. The runtime flow lives in
//! `game_loop/character/henna.rs`.

use commons::network::PacketWriter;

use super::{ex, opcodes};
use crate::model::stats::BaseStat;

/// One dye line for the equip window: `(dye_id, dye_item_id, wear count, wear
/// fee)`.
pub type HennaLine = (i32, i32, i32, i64);

/// The order every henna packet (and `GMHennaInfo`) writes the base stats in.
/// Two more slots follow on the wire, LUC and CHA, which Essence no longer has
/// and writes as 0.
pub const HENNA_STAT_ORDER: [BaseStat; 6] = [
    BaseStat::Int,
    BaseStat::Str,
    BaseStat::Con,
    BaseStat::Men,
    BaseStat::Dex,
    BaseStat::Wit,
];

/// The player's six worn-henna stat sums, in [`HENNA_STAT_ORDER`].
pub type HennaStatWire = [i16; 6];

/// Port of `serverpackets/HennaInfo` — the worn-dye panel: per-stat totals, the
/// worn slot count, and the worn dye ids. `dyes` = `(dye_id, allowed_for_class)`.
pub fn henna_info(sums: HennaStatWire, worn_slots: i32, dyes: &[(i32, bool)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::HENNA_INFO);
    for v in sums {
        w.write_i16(v);
    }
    w.write_i16(0); // LUC
    w.write_i16(0); // CHA
    w.write_i32(worn_slots); // 3 - empty slots
    w.write_i32(dyes.len() as i32);
    for &(dye_id, allowed) in dyes {
        w.write_i32(dye_id);
        w.write_i32(allowed as i32);
    }
    w.write_i32(0); // Premium Slot Dye ID
    w.write_i32(0); // Premium Slot Dye Time Left
    w.write_i32(0); // Premium Slot Dye isValid
    w.into_bytes()
}
/// Port of `serverpackets/HennaEquipList` — the draw window: dyes the player's
/// class may wear and currently holds the item for. Java counts every dye the
/// class may wear but writes only the held ones; the count here is of the
/// lines written, so the client does not misread the list.
pub fn henna_equip_list(adena: i64, lines: &[HennaLine]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::HENNA_EQUIP_LIST);
    w.write_i64(adena);
    w.write_i32(3); // available equip slots
    w.write_i32(lines.len() as i32);
    for &(dye_id, item_id, count, fee) in lines {
        w.write_i32(dye_id);
        w.write_i32(item_id);
        w.write_i32(count);
        w.write_i64(fee);
    }
    w.into_bytes()
}

/// Port of `serverpackets/HennaRemoveList`. Essence comments the whole body
/// out; the four-slot window reads `NewHennaList` instead.
pub fn henna_remove_list() -> Vec<u8> {
    vec![opcodes::HENNA_UNEQUIP_LIST]
}

/// Six `(current: i32, preview: i16)` stat pairs, in [`HENNA_STAT_ORDER`],
/// for the item-info previews.
pub type StatPreview = [(i32, i16); 6];

/// Port of `serverpackets/HennaItemDrawInfo` — the "draw this dye" preview:
/// costs + the current vs. after-adding stat columns. Essence drops the
/// LUC/CHA pairs and the duration for one unnamed int.
pub fn henna_item_draw_info(
    dye: &crate::data::henna_data::Henna,
    allowed: bool,
    adena: i64,
    stats: &StatPreview,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::HENNA_ITEM_INFO);
    w.write_i32(dye.dye_id);
    w.write_i32(dye.dye_item_id);
    w.write_i64(dye.wear_count);
    w.write_i64(dye.wear_fee);
    w.write_i32(allowed as i32);
    w.write_i64(adena);
    for &(current, preview) in stats {
        w.write_i32(current);
        w.write_i16(preview);
    }
    w.write_i32(0); // "TODO: Find me!"
    w.into_bytes()
}

/// Port of `serverpackets/HennaItemRemoveInfo` — the "remove this dye" preview.
pub fn henna_item_remove_info(
    dye: &crate::data::henna_data::Henna,
    allowed: bool,
    adena: i64,
    stats: &StatPreview,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::HENNA_UNEQUIP_INFO);
    w.write_i32(dye.dye_id);
    w.write_i32(dye.dye_item_id);
    w.write_i64(dye.cancel_count);
    w.write_i64(dye.cancel_fee);
    w.write_i32(allowed as i32);
    w.write_i64(adena);
    for &(current, preview) in stats {
        w.write_i32(current);
        w.write_i16(preview);
    }
    for _luc_cha in 0..2 {
        w.write_i32(0);
        w.write_i16(0);
    }
    w.write_i32(dye.duration.wrapping_mul(60_000));
    w.into_bytes()
}

/// Port of `newhenna/NewHennaList` — the four-slot panel. The potential
/// fields (poten id, enchant level/exp, active step, the daily counters and
/// the reset items) are E9's; until then they are the values Java writes for
/// a character who never touched them: poten 0, enchant level 1, daily step 1,
/// daily count 20, reset count 0, no reset items, every slot unlocked.
pub fn new_henna_list(send_type: u8, dyes: &[Option<i32>], available_slots: i32) -> Vec<u8> {
    const DAILY_STEP: i16 = 1;
    const DAILY_COUNT: i16 = 20;
    let mut w = ex(opcodes::EX_NEW_HENNA_LIST);
    w.write_u8(send_type);
    w.write_i16(DAILY_STEP);
    w.write_i16(DAILY_COUNT);
    w.write_i16(1); // reset count + 1
    w.write_i16(-1); // unlimited resets
    w.write_i32(0); // reset items
    w.write_i32(dyes.len() as i32);
    for (i, dye) in dyes.iter().enumerate() {
        w.write_i32(dye.unwrap_or(0));
        w.write_i32(0); // poten id
        w.write_u8((i as i32 + 1 != available_slots) as u8);
        w.write_i16(1); // enchant level
        w.write_i32(0); // enchant exp
        w.write_i16(0); // active step
        w.write_i16(DAILY_STEP);
        w.write_i16(DAILY_COUNT);
        w.write_i16(1); // unlock slot
    }
    w.into_bytes()
}

/// Port of `newhenna/NewHennaEquip`.
pub fn new_henna_equip(slot: u8, dye_id: i32, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_EQUIP);
    w.write_u8(slot);
    w.write_i32(dye_id);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaUnequip`.
pub fn new_henna_unequip(slot: u8, success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_UNEQUIP);
    w.write_u8(slot);
    w.write_u8(success as u8);
    w.into_bytes()
}
