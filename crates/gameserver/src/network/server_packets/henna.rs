//! Henna / dye symbol packets (G16). Ports of `serverpackets/HennaInfo`,
//! `HennaEquipList`, `HennaRemoveList`, `HennaItemDrawInfo`,
//! `HennaItemRemoveInfo` and the Essence `newhenna/NewHennaList`,
//! `NewHennaEquip`, `NewHennaUnequip` and the `NewHennaPoten*` potential
//! packets. The runtime flow lives in `game_loop/character/henna.rs`.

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

/// One slot of `NewHennaList`: the worn dye (0 for none) and its potential.
#[derive(Debug, Clone, Copy)]
pub struct HennaPotenLine {
    pub dye_id: i32,
    pub poten_id: i32,
    pub enchant_level: i32,
    pub enchant_exp: i32,
    pub active_step: i32,
    pub unlock_slot: i32,
}

/// `NewHennaList`'s counters: the daily step and count, and the resets
/// bought today.
#[derive(Debug, Clone, Copy)]
pub struct HennaDaily {
    pub step: i32,
    pub count: i32,
    pub resets: i32,
}

/// Port of `newhenna/NewHennaList` — the four-slot panel. The per-slot
/// "locked" byte is Java's `i != availableSlots`, set on every slot but the
/// last available one.
pub fn new_henna_list(
    send_type: u8,
    daily: HennaDaily,
    reset_items: &[(i32, i64)],
    slots: &[HennaPotenLine],
    available_slots: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_LIST);
    w.write_u8(send_type);
    w.write_i16(daily.step as i16);
    w.write_i16(daily.count as i16);
    w.write_i16((daily.resets + 1) as i16);
    w.write_i16(-1); // unlimited resets
    w.write_i32(reset_items.len() as i32);
    for &(id, count) in reset_items {
        w.write_i32(id);
        w.write_i64(count);
    }
    w.write_i32(slots.len() as i32);
    for (i, s) in slots.iter().enumerate() {
        w.write_i32(s.dye_id);
        w.write_i32(s.poten_id);
        w.write_u8((i as i32 + 1 != available_slots) as u8);
        w.write_i16(s.enchant_level as i16);
        w.write_i32(s.enchant_exp);
        w.write_i16(s.active_step as i16);
        w.write_i16(daily.step as i16);
        w.write_i16(daily.count as i16);
        w.write_i16(s.unlock_slot as i16);
    }
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenSelect`.
pub fn new_henna_poten_select(
    slot: i32,
    poten_id: i32,
    active_step: i32,
    success: bool,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_POTEN_SELECT);
    w.write_u8(slot as u8);
    w.write_i32(poten_id);
    w.write_i16(active_step as i16);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenEnchant`; the daily step and count go out
/// twice, as Java writes them.
pub fn new_henna_poten_enchant(
    slot: i32,
    poten: &HennaPotenLine,
    daily_step: i32,
    daily_count: i32,
    success: bool,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_POTEN_ENCHANT);
    w.write_u8(slot as u8);
    w.write_i16(poten.enchant_level as i16);
    w.write_i32(poten.enchant_exp);
    w.write_i16(daily_step as i16);
    w.write_i16(daily_count as i16);
    w.write_i16(poten.active_step as i16);
    w.write_u8(success as u8);
    w.write_i16(daily_step as i16);
    w.write_i16(daily_count as i16);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenCompose`.
pub fn new_henna_poten_compose(
    result_henna_id: i32,
    result_item_id: i32,
    success: bool,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_COMPOSE);
    w.write_i32(result_henna_id);
    w.write_i32(result_item_id);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaComposeProbList`: `count` heads the list
/// whatever the number of `(dye, [(itemTwo, chance × 100)])` entries
/// after it, as Java writes it.
pub fn new_henna_compose_prob_list(count: i32, dyes: &[(i32, Vec<(i32, i32)>)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_COMPOSE_PROB_LIST);
    w.write_i32(count);
    for (dye_id, rows) in dyes {
        w.write_i32(*dye_id);
        w.write_i32(rows.len() as i32);
        for &(item_two, chance) in rows {
            w.write_i32(item_two);
            w.write_i32(chance);
        }
    }
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenEnchantReset`.
pub fn new_henna_poten_enchant_reset(success: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_POTEN_ENCHANT_RESET);
    w.write_u8(success as u8);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenOpenslot`.
pub fn new_henna_poten_openslot(success: bool, slot: i32, step: i32, active_step: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_POTEN_OPENSLOT);
    w.write_i32(success as i32);
    w.write_i32(slot);
    w.write_i32(step);
    w.write_i32(active_step);
    w.into_bytes()
}

/// Port of `newhenna/NewHennaPotenOpenslotProbInfo`: Java's fixed answer, a
/// sure unlock for 10000 adena (with a fee count of 0).
pub fn new_henna_poten_openslot_prob_info(slot: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_NEW_HENNA_POTEN_OPENSLOT_PROB_INFO);
    w.write_i32(slot);
    w.write_i32(10000); // chance
    w.write_i32(0); // fee size
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i64(10000);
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
