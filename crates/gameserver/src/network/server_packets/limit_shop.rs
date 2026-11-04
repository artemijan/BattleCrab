//! The L-Coin store, special craft and clan shop: `serverpackets/limitshop`
//! and `ExBRBuyProduct`.

use super::{ex, opcodes};
use crate::data::limit_shop_data::LimitShopProduct;

/// The five production chances as the client reads them, `chance * 100000`:
/// a 100 in slots 2–4 means "the rest", and slot 5 is what slot 4 leaves.
fn prob_list(product: &LimitShopProduct) -> [i32; 5] {
    let p = &product.productions;
    let chance1 = p[0].chance;
    let chance2 = if p[1].chance == 100.0 {
        100.0 - chance1
    } else {
        p[1].chance
    };
    let sum2 = chance1 + chance2;
    let chance3 = if p[2].chance == 100.0 {
        100.0 - sum2
    } else {
        p[2].chance
    };
    let sum3 = sum2 + chance3;
    let chance4 = if p[3].chance == 100.0 {
        100.0 - sum3
    } else {
        p[3].chance
    };
    let chance5 = if p[3].chance != 100.0 {
        100.0 - (sum3 + chance4)
    } else {
        0.0
    };
    [chance1, chance2, chance3, chance4, chance5].map(|c| (c * 100_000.0) as i32)
}

/// `ExPurchaseLimitShopItemListNew` (0xFE:0x254): one page of shop 3 or
/// 100, each product with the purchases its account has left.
pub fn ex_purchase_limit_shop_item_list_new(
    shop_type: i32,
    page: i32,
    total_pages: i32,
    products: &[(&LimitShopProduct, i32)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PURCHASE_LIMIT_SHOP_ITEM_LIST_NEW);
    w.write_u8(shop_type as u8);
    w.write_u8(page as u8);
    w.write_u8(total_pages as u8);
    w.write_i32(products.len() as i32);
    for &(product, remaining) in products {
        w.write_i32(product.id);
        w.write_i32(product.productions[0].id);
        for i in 0..5 {
            w.write_i32(product.ingredient_ids[i]);
        }
        for i in 0..5 {
            w.write_i64(product.ingredient_quantities[i]);
        }
        for i in 0..5 {
            w.write_i16(product.ingredient_enchants[i] as i16);
        }
        w.write_i32(remaining);
        w.write_i32(0); // nRemainSec
        w.write_i32(0); // nRemainServerItemAmount
        w.write_i16(0); // sCircleNum
        for chance in prob_list(product) {
            w.write_i32(chance);
        }
    }
    w.into_bytes()
}

/// One `ExPurchaseLimitCraftItemList` row.
pub struct LimitCraftRow<'a> {
    pub product: &'a LimitShopProduct,
    pub remaining: i32,
    pub remain_sec: i32,
    pub start_time: i32,
}

/// `ExPurchaseLimitCraftItemList` (0xFE:0x3BD): one page of special craft.
pub fn ex_purchase_limit_craft_item_list(
    page: i32,
    total_pages: i32,
    rows: &[LimitCraftRow],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PURCHASE_LIMIT_CRAFT_ITEM_LIST);
    w.write_u8(page as u8);
    w.write_u8(total_pages as u8);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.product.id); // nSlotNum
        w.write_i32(row.product.productions[0].id); // nItemClassID
        w.write_i32(row.remaining);
        w.write_i32(row.remain_sec);
        w.write_i32(0); // nRemainServerItemAmount
        for chance in prob_list(row.product) {
            w.write_i32(chance);
        }
        w.write_i32(row.start_time);
    }
    w.into_bytes()
}

/// `ExPurchaseLimitShopItemResult` (0xFE:0x209): `rewards` are
/// `(reward index, item id, count)`.
pub fn ex_purchase_limit_shop_item_result(
    success: bool,
    shop_type: i32,
    product_id: i32,
    remaining_info: i32,
    rewards: &[(i32, i32, i32)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PURCHASE_LIMIT_SHOP_ITEM_BUY);
    w.write_u8(u8::from(!success));
    w.write_u8(shop_type as u8);
    w.write_i32(product_id);
    w.write_i32(rewards.len() as i32);
    for &(index, item_id, count) in rewards {
        w.write_u8(index as u8);
        w.write_i32(item_id);
        w.write_i32(count);
    }
    w.write_i32(remaining_info);
    w.into_bytes()
}

/// `ExItemAnnounce.ENCHANT`: "enchanted up to".
pub const ITEM_ANNOUNCE_ENCHANT: u8 = 0;

/// `ExItemAnnounce.RANDOM_CRAFT`: "obtained from random creation".
pub const ITEM_ANNOUNCE_RANDOM_CRAFT: u8 = 2;

/// `ExItemAnnounce.SPECIAL_CREATION`: "obtained from special creation".
pub const ITEM_ANNOUNCE_SPECIAL_CREATION: u8 = 3;

/// `ExItemAnnounce.EVENT_PARTICIPATE`: "obtained from the secret shop".
pub const ITEM_ANNOUNCE_EVENT_PARTICIPATE: u8 = 5;

/// `ExItemAnnounce` (0xFE:0x201): the server-wide line for a rare item.
pub fn ex_item_announce(kind: u8, name: &str, item_id: i32, enchant: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ITEM_ANNOUNCE);
    w.write_u8(kind);
    w.write_sized_string(name);
    w.write_i32(item_id);
    w.write_u8(enchant as u8);
    w.write_i32(0); // chest item id
    w.into_bytes()
}

/// `ExBrProductReplyType.INVENTORY_OVERFLOW`.
pub const BR_REPLY_INVENTORY_OVERFLOW: i32 = -4;
/// `ExBrProductReplyType.INVALID_USER_STATE`.
pub const BR_REPLY_INVALID_USER_STATE: i32 = -11;

/// `ExBRBuyProduct` (0xFE:0xDC).
pub fn ex_br_buy_product(reply: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_BUY_PRODUCT_ACK);
    w.write_i32(reply);
    w.into_bytes()
}
