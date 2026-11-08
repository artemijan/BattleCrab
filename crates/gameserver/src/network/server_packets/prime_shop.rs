//! The prime shop packets (`serverpackets/primeshop`) and
//! `ExBrProductReplyType`.

use super::{ex, opcodes};
use crate::data::prime_shop_data::{PrimeShopGroup, PrimeShopItem};

/// `ExBrProductReplyType`.
pub const BR_REPLY_SUCCESS: i32 = 1;
pub const BR_REPLY_LACK_OF_POINT: i32 = -1;
pub const BR_REPLY_INVALID_PRODUCT: i32 = -2;
pub const BR_REPLY_INVENTORY_OVERFLOW: i32 = -4;
pub const BR_REPLY_BEFORE_SALE_DATE: i32 = -7;
pub const BR_REPLY_AFTER_SALE_DATE: i32 = -8;
pub const BR_REPLY_INVALID_USER: i32 = -9;
pub const BR_REPLY_INVALID_USER_STATE: i32 = -11;
pub const BR_REPLY_NOT_DAY_OF_WEEK: i32 = -12;
pub const BR_REPLY_SOLD_OUT: i32 = -14;

/// `ExBRBuyProduct` (0xFE:0xDC).
pub fn ex_br_buy_product(reply: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_BUY_PRODUCT_ACK);
    w.write_i32(reply);
    w.into_bytes()
}

/// `ExBRGamePoint` (0xFE:0xD9): the player and their prime points.
pub fn ex_br_game_point(object_id: i32, points: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_NOTIFY_GAME_POINT);
    w.write_i32(object_id);
    w.write_i64(i64::from(points));
    w.write_i32(0);
    w.into_bytes()
}

fn write_items(w: &mut commons::network::PacketWriter, items: &[PrimeShopItem]) {
    for item in items {
        w.write_i32(item.id);
        w.write_i32(item.count);
        w.write_i32(item.weight);
        w.write_i32(item.tradable);
    }
}

/// One `ExBRProductList` row: the product and the stock pair it shows,
/// which is the reached limit twice once an account limit is used up.
pub struct ProductRow<'a> {
    pub group: &'a PrimeShopGroup,
    pub stock: (i32, i32),
}

/// `ExBRProductList` (0xFE:0xDA): the adena, a zero hero-coin count, the
/// list type and the products.
pub fn ex_br_product_list(adena: i64, list_type: u8, rows: &[ProductRow]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_PRODUCT_LIST_ACK);
    w.write_i64(adena);
    w.write_i64(0); // hero coins
    w.write_u8(list_type);
    w.write_i32(rows.len() as i32);
    for row in rows {
        let g = row.group;
        w.write_i32(g.br_id);
        w.write_u8(g.category as u8);
        w.write_u8(g.payment_type as u8);
        w.write_i32(g.price);
        w.write_u8(g.panel_type as u8);
        w.write_i32(g.recommended);
        w.write_i32(g.start_sale);
        w.write_i32(g.end_sale);
        w.write_u8(g.days_of_week as u8);
        w.write_u8(g.start_hour as u8);
        w.write_u8(g.start_minute as u8);
        w.write_u8(g.stop_hour as u8);
        w.write_u8(g.stop_minute as u8);
        w.write_i32(row.stock.0);
        w.write_i32(row.stock.1);
        w.write_u8(g.sale_percent as u8);
        w.write_u8(g.min_level as u8);
        w.write_u8(g.max_level as u8);
        w.write_i32(g.min_birthday);
        w.write_i32(g.max_birthday);
        let (days, amount) = if g.account_daily_limit > 0 {
            (1, g.account_daily_limit)
        } else if g.account_buy_limit > 0 {
            (-1, g.account_buy_limit)
        } else {
            (0, 0)
        };
        w.write_i32(days);
        w.write_i32(amount);
        w.write_u8(g.items.len() as u8);
        write_items(&mut w, &g.items);
    }
    w.into_bytes()
}

/// `ExBRProductInfo` (0xFE:0xDB): the product, then the player's adena,
/// prime points and hero coins.
pub fn ex_br_product_info(g: &PrimeShopGroup, adena: i64, points: i32, coins: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_PRODUCT_INFO_ACK);
    w.write_i32(g.br_id);
    w.write_i32(g.price);
    w.write_i32(g.items.len() as i32);
    write_items(&mut w, &g.items);
    w.write_i64(adena);
    w.write_i64(i64::from(points));
    w.write_i64(coins);
    w.into_bytes()
}
