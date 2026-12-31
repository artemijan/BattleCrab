use super::opcodes;
use commons::network::{
    Field::{I32, I64, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

/// The wire flag is the negation of `is_dwarven` (0 dwarven, 1 common).
/// `recipes` are recipe-list ids in book order.
#[must_use]
pub fn recipe_book_item_list(is_dwarven: bool, max_mp: i32, recipes: &[i32]) -> Vec<u8> {
    let mut w = opcodes::RECIPE_BOOK_ITEM_LIST.writer();
    w.write_i32(i32::from(!is_dwarven));
    w.write_i32(max_mp);
    write_book(&mut w, recipes);
    w.into_bytes()
}

fn write_book(w: &mut PacketWriter, recipes: &[i32]) {
    w.write_i32(recipes.len().to_i32());
    for (i, &recipe_id) in recipes.iter().enumerate() {
        w.write_i32(recipe_id);
        w.write_i32(i.to_i32() + 1);
    }
}

/// `success` is the last attempt's outcome, `None` when the window is only
/// opened. A positive `offering_max`, the adena worth of a full offering, opens
/// the offering pane.
pub fn recipe_item_make_info(
    id: i32,
    is_dwarven: bool,
    cur_mp: i32,
    max_mp: i32,
    success: Option<bool>,
    offering_max: i64,
) -> Vec<u8> {
    opcodes::RECIPE_ITEM_MAKE_INFO.packet(&[
        I32(id),
        I32(i32::from(!is_dwarven)),
        I32(cur_mp),
        I32(max_mp),
        I32(success.map_or(-1, i32::from)),
        U8(u8::from(offering_max > 0)),
        I64(offering_max),
    ])
}

/// `store` is `(recipe_list_id, cost)`.
#[must_use]
pub fn recipe_shop_manage_list(
    seller_oid: i32,
    adena: i32,
    is_dwarven: bool,
    recipes: &[i32],
    store: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = opcodes::RECIPE_SHOP_MANAGE_LIST.writer();
    w.write_i32(seller_oid);
    w.write_i32(adena);
    w.write_i32(i32::from(!is_dwarven));
    write_book(&mut w, recipes);
    w.write_i32(store.len().to_i32());
    for &(recipe_id, cost) in store {
        w.write_i32(recipe_id);
        w.write_i32(0);
        w.write_i64(cost);
    }
    w.into_bytes()
}

/// `store` is `(recipe_list_id, cost)`.
#[must_use]
pub fn recipe_shop_sell_list(
    manufacturer_oid: i32,
    cur_mp: i32,
    max_mp: i32,
    buyer_adena: i64,
    store: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = opcodes::RECIPE_SHOP_SELL_LIST.writer();
    w.write_i32s(&[manufacturer_oid, cur_mp, max_mp]);
    w.write_i64(buyer_adena);
    w.write_rows(store, |&(recipe_id, cost)| {
        [I32(recipe_id), I32(0), I64(cost)]
    });
    w.into_bytes()
}

pub fn recipe_shop_item_info(
    manufacturer_oid: i32,
    recipe_id: i32,
    cur_mp: i32,
    max_mp: i32,
    success: Option<bool>,
    price: i64,
    offering_max: i64,
) -> Vec<u8> {
    opcodes::RECIPE_SHOP_ITEM_INFO.packet(&[
        I32(manufacturer_oid),
        I32(recipe_id),
        I32(cur_mp),
        I32(max_mp),
        I32(success.map_or(-1, i32::from)),
        I64(price),
        U8(u8::from(offering_max > 0)),
        I64(offering_max),
    ])
}

/// An empty `title` clears it.
#[must_use]
pub fn recipe_shop_msg(player_oid: i32, title: &str) -> Vec<u8> {
    opcodes::RECIPE_SHOP_MSG.packet(&[I32(player_oid), Str(title)])
}
