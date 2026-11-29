//! The beauty shop packets: see `game_loop::character::beauty`.

use super::{ex, opcodes};
use crate::data::beauty_shop_data::{BeautyData, BeautyItem};

/// `ExResponseBeautyList.SHOW_HAIRSTYLE`.
pub const BEAUTY_SHOW_HAIRSTYLE: i32 = 0;
/// `ExResponseBeautyList.SHOW_FACESHAPE`.
pub const BEAUTY_SHOW_FACESHAPE: i32 = 1;
/// `ExResponseBeautyRegistReset.CHANGE`.
pub const BEAUTY_CHANGE: i32 = 0;
/// `ExResponseBeautyRegistReset.RESTORE`.
pub const BEAUTY_RESTORE: i32 = 1;
/// `ExResponseBeautyRegistReset.FAILURE`.
pub const BEAUTY_FAILURE: i32 = 0;
/// `ExResponseBeautyRegistReset.SUCCESS`.
pub const BEAUTY_SUCCESS: i32 = 1;

fn write_entry(w: &mut commons::network::PacketWriter, key: i32, item: &BeautyItem) {
    w.write_i32(key);
    w.write_i32(item.id);
    w.write_i32(item.adena);
    w.write_i32(item.reset_adena);
    w.write_i32(item.beauty_shop_ticket);
    w.write_i32(1); // limit
}

/// `ExBeautyItemList` (0xFE:0x17C): the hairs (type 0), the faces (type 1)
/// and every hair's colours keyed by the hair (type 2), each with its
/// prices and a limit of 1.
pub fn ex_beauty_item_list(data: &BeautyData) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BEAUTY_ITEM_LIST);
    for (kind, list) in [(0, &data.hairs), (1, &data.faces)] {
        w.write_i32(kind);
        w.write_i32(list.len() as i32);
        for item in list {
            write_entry(&mut w, 0, item);
        }
    }
    w.write_i32(2);
    w.write_i32(data.hairs.iter().map(|h| h.colors.len() as i32).sum());
    for hair in &data.hairs {
        for color in &hair.colors {
            write_entry(&mut w, hair.id, color);
        }
    }
    w.into_bytes()
}

/// `ExResponseBeautyList` (0xFE:0x138): the adena, the tickets, the type
/// and the ids of its list, each with a limit of 1.
pub fn ex_response_beauty_list(
    adena: i64,
    tickets: i64,
    kind: i32,
    items: &[BeautyItem],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_BEAUTY_LIST);
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(kind);
    w.write_i32(items.len() as i32);
    for item in items {
        w.write_i32(item.id);
        w.write_i32(1);
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `ExResponseBeautyRegistReset` (0xFE:0x139): the adena, the tickets, the
/// type and result, then the visual hair, face and hair colour.
pub fn ex_response_beauty_regist_reset(
    adena: i64,
    tickets: i64,
    kind: i32,
    result: i32,
    look: [i32; 3],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_BEAUTY_REGIST_RESET);
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(kind);
    w.write_i32(result);
    for v in look {
        w.write_i32(v);
    }
    w.into_bytes()
}
