//! Henna / dye symbol packets (G16). Ports of `serverpackets/HennaInfo`,
//! `HennaEquipList`, `HennaRemoveList`, `HennaItemDrawInfo`,
//! `HennaItemRemoveInfo`. The runtime flow lives in `game_loop/character/henna.rs`.

use super::opcodes;
use commons::network::{Field::I32, Opcode, PacketWriter};
use commons::number::ToNumber;

use data::model::stats::BaseStat;

/// One dye line for the equip window: `(dye_id, dye_item_id, wear count, wear
/// fee, allowed, duration)`.
pub type HennaLine = (i32, i32, i64, i64, bool, i32);

/// One worn dye in the remove window: `(dye_id, dye_item_id, cancel count,
/// cancel fee)`.
pub type HennaRemoveLine = (i32, i32, i64, i64);

/// The order every henna packet (and `GMHennaInfo`) writes the base stats in.
pub const HENNA_STAT_ORDER: [BaseStat; 8] = [
    BaseStat::Int,
    BaseStat::Str,
    BaseStat::Con,
    BaseStat::Men,
    BaseStat::Dex,
    BaseStat::Wit,
    BaseStat::Luc,
    BaseStat::Cha,
];

/// The player's eight worn-henna stat sums, in [`HENNA_STAT_ORDER`].
pub type HennaStatWire = [i16; 8];

/// Port of `serverpackets/HennaInfo` — the worn-dye panel: per-stat totals,
/// Java's slot count (`3 - getHennaEmptySlots()`), the regular slots' dyes as
/// `(dye_id, allowed_for_class)`, and the premium slot as `(dye_id, time left
/// in seconds or the raw duration, allowed)`.
#[must_use]
pub fn henna_info(
    sums: HennaStatWire,
    slots: i32,
    dyes: &[(i32, bool)],
    premium: Option<(i32, i32, bool)>,
) -> Vec<u8> {
    let mut w = opcodes::HENNA_INFO.writer();
    for v in sums {
        w.write_i16(v);
    }
    w.write_i32(slots);
    w.write_rows(dyes, |&(dye_id, allowed)| {
        [I32(dye_id), I32(i32::from(allowed))]
    });
    write_premium_dye(&mut w, premium);
    w.into_bytes()
}

/// The premium slot, `(dye_id, time, allowed)`: zeros when it is empty.
pub(super) fn write_premium_dye(w: &mut PacketWriter, premium: Option<(i32, i32, bool)>) {
    let (dye_id, time, allowed) = premium.unwrap_or((0, 0, false));
    w.write_i32(dye_id);
    w.write_i32(time);
    w.write_i32(i32::from(allowed));
}

/// Port of `serverpackets/HennaEquipList` — the draw window: dyes the player's
/// class may wear and currently holds the item for. Java counts every dye the
/// class may wear but writes only the held ones; the count here is of the
/// lines written, so the client does not misread the list.
#[must_use]
pub fn henna_equip_list(adena: i64, lines: &[HennaLine]) -> Vec<u8> {
    let mut w = opcodes::HENNA_EQUIP_LIST.writer();
    w.write_i64(adena);
    w.write_i32(3); // available equip slots
    w.write_i32(lines.len().to_i32());
    for &(dye_id, item_id, count, fee, allowed, duration) in lines {
        w.write_i32(dye_id);
        w.write_i32(item_id);
        w.write_i64(count);
        w.write_i64(fee);
        w.write_i32(i32::from(allowed));
        w.write_i32(duration);
    }
    w.into_bytes()
}

/// Port of `serverpackets/HennaRemoveList` — the remove window: the worn dyes,
/// all four slots, under Java's "max size" and "slots used" counts.
#[must_use]
pub fn henna_remove_list(adena: i64, max: i32, used: i32, lines: &[HennaRemoveLine]) -> Vec<u8> {
    let mut w = opcodes::HENNA_UNEQUIP_LIST.writer();
    w.write_i64(adena);
    w.write_i32(max);
    w.write_i32(used);
    for &(dye_id, item_id, count, fee) in lines {
        w.write_i32(dye_id);
        w.write_i32(item_id);
        w.write_i64(count);
        w.write_i64(fee);
        w.write_i32(0);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// Eight `(current: i32, preview: i16)` stat pairs, in [`HENNA_STAT_ORDER`],
/// for the item-info previews.
pub type StatPreview = [(i32, i16); 8];

/// What both previews say of the player: whether the dye is for them, the
/// adena they have, and the stat columns.
fn write_terms(w: &mut PacketWriter, allowed: bool, adena: i64, stats: &StatPreview) {
    w.write_i32(i32::from(allowed));
    w.write_i64(adena);
    for &(current, preview) in stats {
        w.write_i32(current);
        w.write_i16(preview);
    }
}

/// Port of `serverpackets/HennaItemDrawInfo` — the "draw this dye" preview:
/// costs + the current vs. after-adding stat columns.
#[must_use]
pub fn henna_item_draw_info(
    dye: &data::henna_data::Henna,
    allowed: bool,
    adena: i64,
    stats: &StatPreview,
) -> Vec<u8> {
    let mut w = opcodes::HENNA_ITEM_INFO.writer();
    w.write_i32(dye.dye_id);
    w.write_i32(dye.dye_item_id);
    w.write_i64(dye.wear_count);
    w.write_i64(dye.wear_fee);
    write_terms(&mut w, allowed, adena, stats);
    w.write_i32(dye.duration);
    w.into_bytes()
}

/// Port of `serverpackets/HennaItemRemoveInfo` — the "remove this dye" preview.
#[must_use]
pub fn henna_item_remove_info(
    dye_id: i32,
    item_id: i32,
    count: i64,
    fee: i64,
    allowed: bool,
    adena: i64,
    stats: &StatPreview,
) -> Vec<u8> {
    let mut w = opcodes::HENNA_UNEQUIP_INFO.writer();
    w.write_i32(dye_id);
    w.write_i32(item_id);
    w.write_i64(count);
    w.write_i64(fee);
    write_terms(&mut w, allowed, adena, stats);
    w.write_i32(0);
    w.into_bytes()
}
