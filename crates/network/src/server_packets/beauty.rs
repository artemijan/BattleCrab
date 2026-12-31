//! Beauty Shop server packets. The flow lives in
//! `game_loop::character::beauty_shop`.

use super::opcodes;
use commons::network::{
    Field::{I32, I64},
    Opcode,
};
use commons::number::ToNumber;
use data::beauty_shop::{BeautyData, BeautyItem};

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
#[must_use]
pub fn ex_show_beauty_menu(kind: i32, (hair, hair_color, face): (i32, i32, i32)) -> Vec<u8> {
    opcodes::EX_SHOW_BEAUTY_MENU.ints(&[kind, hair, hair_color, face])
}

/// `ExResponseBeautyList`: the hair or face ids on offer.
pub fn ex_response_beauty_list<'a>(
    adena: i64,
    tickets: i64,
    kind: i32,
    items: impl ExactSizeIterator<Item = &'a BeautyItem>,
) -> Vec<u8> {
    let mut w = opcodes::EX_RESPONSE_BEAUTY_LIST.writer();
    w.write_i64(adena);
    w.write_i64(tickets);
    w.write_i32(kind);
    w.write_i32(items.len().to_i32());
    for item in items {
        w.write_i32(item.id);
        w.write_i32(1); // Limit
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `ExResponseBeautyRegistReset`: the result of a change or a restore, with
/// the wallet and the look after it.
#[must_use]
pub fn ex_response_beauty_regist_reset(
    adena: i64,
    tickets: i64,
    kind: i32,
    result: i32,
    (hair, hair_color, face): (i32, i32, i32),
) -> Vec<u8> {
    opcodes::EX_RESPONSE_BEAUTY_REGIST_RESET.packet(&[
        I64(adena),
        I64(tickets),
        I32(kind),
        I32(result),
        I32(hair),
        I32(face),
        I32(hair_color),
    ])
}

/// `ExResponseResetList`: the wallet and the character's own look, for the
/// restore page.
#[must_use]
pub fn ex_response_reset_list(
    adena: i64,
    tickets: i64,
    (hair, hair_color, face): (i32, i32, i32),
) -> Vec<u8> {
    opcodes::EX_RESPONSE_RESET_LIST.packet(&[
        I64(adena),
        I64(tickets),
        I32(hair),
        I32(hair_color),
        I32(face),
    ])
}

/// `ExBeautyItemList`: every hair, face and hair colour with its prices.
#[must_use]
pub fn ex_beauty_item_list(data: &BeautyData) -> Vec<u8> {
    fn entry(w: &mut commons::network::PacketWriter, first: i32, item: &BeautyItem) {
        w.write_i32(first);
        w.write_i32(item.id);
        w.write_i32(item.adena);
        w.write_i32(item.reset_adena);
        w.write_i32(item.beauty_shop_ticket);
        w.write_i32(1); // Limit
    }
    let mut w = opcodes::EX_BEAUTY_ITEM_LIST.writer();
    w.write_i32(0); // HAIR_TYPE
    w.write_i32(data.hairs.len().to_i32());
    for hair in data.hairs.values() {
        entry(&mut w, 0, hair);
    }
    w.write_i32(1); // FACE_TYPE
    w.write_i32(data.faces.len().to_i32());
    for face in data.faces.values() {
        entry(&mut w, 0, face);
    }
    w.write_i32(2); // COLOR_TYPE
    let colors: usize = data.hairs.values().map(|h| h.colors.len()).sum();
    w.write_i32(colors.to_i32());
    for hair in data.hairs.values() {
        for color in hair.colors.values() {
            entry(&mut w, hair.id, color);
        }
    }
    w.into_bytes()
}
