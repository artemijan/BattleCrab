use super::opcodes;
use commons::network::{Field::I32, Opcode, PacketWriter};
use commons::number::ToNumber;

use data::model::stats::BaseStat;

/// `(dye_id, dye_item_id, wear count, wear fee, allowed, duration)`.
pub type HennaLine = (i32, i32, i64, i64, bool, i32);

/// `(dye_id, dye_item_id, cancel count, cancel fee)`.
pub type HennaRemoveLine = (i32, i32, i64, i64);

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

pub type HennaStatWire = [i16; 8];

/// `premium` is `(dye_id, time left in seconds or the full duration, allowed)`.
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

pub(super) fn write_premium_dye(w: &mut PacketWriter, premium: Option<(i32, i32, bool)>) {
    let (dye_id, time, allowed) = premium.unwrap_or((0, 0, false));
    w.write_i32(dye_id);
    w.write_i32(time);
    w.write_i32(i32::from(allowed));
}

/// The count written must be of the lines sent, or the client misreads the
/// list.
#[must_use]
pub fn henna_equip_list(adena: i64, lines: &[HennaLine]) -> Vec<u8> {
    let mut w = opcodes::HENNA_EQUIP_LIST.writer();
    w.write_i64(adena);
    w.write_i32(3);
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

/// Eight `(current, preview)` stat pairs, in [`HENNA_STAT_ORDER`].
pub type StatPreview = [(i32, i16); 8];

fn write_terms(w: &mut PacketWriter, allowed: bool, adena: i64, stats: &StatPreview) {
    w.write_i32(i32::from(allowed));
    w.write_i64(adena);
    for &(current, preview) in stats {
        w.write_i32(current);
        w.write_i16(preview);
    }
}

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
