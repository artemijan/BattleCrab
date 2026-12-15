//! Beauty Shop server packets. The flow lives in
//! [`crate::game_loop::character::beauty_shop`].

use super::ex;
use super::opcodes;
use crate::data::beauty_shop::{BeautyData, BeautyItem};

/// `ExShowBeautyMenu` types.
pub const BEAUTY_MODIFY_APPEARANCE: i32 = 0;
pub const BEAUTY_RESTORE_APPEARANCE: i32 = 1;
/// `ExResponseBeautyList` types.
pub const BEAUTY_SHOW_HAIRSTYLE: i32 = 0;
pub const BEAUTY_SHOW_FACESHAPE: i32 = 1;
/// `ExResponseBeautyRegistReset` types and results.
pub const BEAUTY_CHANGE: i32 = 0;
pub const BEAUTY_RESTORE: i32 = 1;
pub const BEAUTY_FAILURE: i32 = 0;
pub const BEAUTY_SUCCESS: i32 = 1;

/// `ExShowBeautyMenu`: open the shop on `kind`, with the current look.
pub fn ex_show_beauty_menu(kind: i32, (hair, hair_color, face): (i32, i32, i32)) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHOW_BEAUTY_MENU);
    w.write_i32(kind);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    w.into_bytes()
}

/// `ExResponseBeautyList`: the hair or face ids on offer.
pub fn ex_response_beauty_list<'a>(
    adena: i64,
    tickets: i64,
    kind: i32,
    items: impl ExactSizeIterator<Item = &'a BeautyItem>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_BEAUTY_LIST);
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(kind);
    w.write_i32(items.len() as i32);
    for item in items {
        w.write_i32(item.id);
        w.write_i32(1); // Limit
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `ExResponseBeautyRegistReset`: the result of a change or a restore, with
/// the wallet and the look after it.
pub fn ex_response_beauty_regist_reset(
    adena: i64,
    tickets: i64,
    kind: i32,
    result: i32,
    (hair, hair_color, face): (i32, i32, i32),
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_BEAUTY_REGIST_RESET);
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(kind);
    w.write_i32(result);
    w.write_i32(hair);
    w.write_i32(face);
    w.write_i32(hair_color);
    w.into_bytes()
}

/// `ExResponseResetList`: the wallet and the character's own look, for the
/// restore page.
pub fn ex_response_reset_list(
    adena: i64,
    tickets: i64,
    (hair, hair_color, face): (i32, i32, i32),
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_RESPONSE_RESET_LIST);
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    w.into_bytes()
}

/// `ExBeautyItemList`: every hair, face and hair colour with its prices.
pub fn ex_beauty_item_list(data: &BeautyData) -> Vec<u8> {
    fn entry(w: &mut commons::network::PacketWriter, first: i32, item: &BeautyItem) {
        w.write_i32(first);
        w.write_i32(item.id);
        w.write_i32(item.adena);
        w.write_i32(item.reset_adena);
        w.write_i32(item.beauty_shop_ticket);
        w.write_i32(1); // Limit
    }
    let mut w = ex(opcodes::EX_BEAUTY_ITEM_LIST);
    w.write_i32(0); // HAIR_TYPE
    w.write_i32(data.hairs.len() as i32);
    for hair in data.hairs.values() {
        entry(&mut w, 0, hair);
    }
    w.write_i32(1); // FACE_TYPE
    w.write_i32(data.faces.len() as i32);
    for face in data.faces.values() {
        entry(&mut w, 0, face);
    }
    w.write_i32(2); // COLOR_TYPE
    let colors: usize = data.hairs.values().map(|h| h.colors.len()).sum();
    w.write_i32(colors as i32);
    for hair in data.hairs.values() {
        for color in hair.colors.values() {
            entry(&mut w, hair.id, color);
        }
    }
    w.into_bytes()
}
